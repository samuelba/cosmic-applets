//! HTTP/1 requests to an engine's API over its Unix socket.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use cosmic_container_core::{Engine, Error};
use futures::{Stream, StreamExt as _};
use http_body_util::{BodyExt as _, BodyStream, Empty};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::UnixStream;

/// The engines want a Host but do not care which.
const HOST: &str = "localhost";
/// Answers larger than this are refused: `/system/df` of a busy Docker is a few MB.
const MAX_ANSWER: usize = 64 * 1024 * 1024;
/// An event longer than this is no event.
const MAX_LINE: usize = 1024 * 1024;
/// How much of an error's text is kept for the message.
const MAX_REASON: usize = 200;

#[derive(Debug, Clone)]
pub struct Socket {
    engine: Engine,
    path: PathBuf,
}

impl Socket {
    pub fn new(engine: Engine, path: PathBuf) -> Self {
        Self { engine, path }
    }

    pub fn engine(&self) -> Engine {
        self.engine
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sends a request without a body and gives back the body of a 2xx or 304 answer, within
    /// `patience`. A 304 says the container already is as asked.
    pub async fn send(
        &self,
        method: Method,
        path_and_query: &str,
        patience: Duration,
    ) -> Result<Bytes, Error> {
        let exchange = async {
            let response = self.open(method, path_and_query).await?;
            read(response).await
        };
        tokio::time::timeout(patience, exchange)
            .await
            .unwrap_or_else(|_| Err(Error::Unreachable("it took too long".to_owned())))
    }

    /// The answer's body line by line, for as long as the engine sends it. Its end is an error,
    /// as the engine never ends a stream of events on its own.
    pub async fn lines(
        &self,
        path_and_query: &str,
    ) -> Result<impl Stream<Item = Result<Bytes, Error>> + Send + 'static + use<>, Error> {
        let response = self.open(Method::GET, path_and_query).await?;
        let body = BodyStream::new(response.into_body());
        Ok(futures::stream::unfold(
            (body, BytesMut::new(), false),
            |(mut body, mut buffer, ended)| async move {
                loop {
                    if let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                        let line = buffer.split_to(end + 1).freeze();
                        return Some((Ok(line), (body, buffer, ended)));
                    }
                    if ended {
                        return None;
                    }
                    let error = match body.next().await {
                        Some(Ok(frame)) => {
                            if let Ok(data) = frame.into_data() {
                                buffer.extend_from_slice(&data);
                            }
                            if buffer.len() <= MAX_LINE {
                                continue;
                            }
                            buffer.clear();
                            Error::Protocol("an event is too long".to_owned())
                        }
                        Some(Err(error)) => Error::Unreachable(error.to_string()),
                        None => Error::Unreachable("the engine stopped telling".to_owned()),
                    };
                    return Some((Err(error), (body, buffer, true)));
                }
            },
        ))
    }

    async fn open(
        &self,
        method: Method,
        path_and_query: &str,
    ) -> Result<Response<Incoming>, Error> {
        let stream = UnixStream::connect(&self.path)
            .await
            .map_err(|error| connect_error(self.engine, &error))?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!(%error, "engine connection ended");
            }
        });
        let request = Request::builder()
            .method(method)
            .uri(path_and_query)
            .header(hyper::header::HOST, HOST)
            .body(Empty::<Bytes>::new())
            .map_err(|error| Error::Protocol(error.to_string()))?;
        let response = sender
            .send_request(request)
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        let status = response.status();
        if status.is_success() || status == StatusCode::NOT_MODIFIED {
            return Ok(response);
        }
        let body = read(response).await.unwrap_or_default();
        Err(status_error(status, &body))
    }
}

async fn read(response: Response<Incoming>) -> Result<Bytes, Error> {
    http_body_util::Limited::new(response.into_body(), MAX_ANSWER)
        .collect()
        .await
        .map(http_body_util::Collected::to_bytes)
        .map_err(|error| Error::Unreachable(error.to_string()))
}

fn connect_error(engine: Engine, error: &io::Error) -> Error {
    let name = engine.name();
    match (error.kind(), engine) {
        (io::ErrorKind::PermissionDenied, Engine::Docker) => Error::Denied(
            "This user may not use Docker. Add yourself to the docker group \
             (sudo usermod -aG docker $USER), then log in again."
                .to_owned(),
        ),
        (io::ErrorKind::PermissionDenied, Engine::Podman) => {
            Error::Denied("This user may not use Podman's socket.".to_owned())
        }
        (io::ErrorKind::NotFound, Engine::Podman) => {
            Error::Missing("Podman's socket is off.".to_owned())
        }
        (io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused, _) => {
            Error::Missing(format!("{name} is not running."))
        }
        _ => Error::Unreachable(error.to_string()),
    }
}

/// The engines explain their errors as `{"message": "…"}`.
fn status_error(status: StatusCode, body: &[u8]) -> Error {
    let text = String::from_utf8_lossy(body);
    let message = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|json| json.get("message")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| text.into_owned());
    Error::Status {
        status: status.as_u16(),
        reason: message.trim().chars().take(MAX_REASON).collect(),
    }
}

/// `text` safe to put in a path segment or a query value.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            escaped.push(char::from(byte));
        } else {
            let _ = write!(escaped, "%{byte:02X}");
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_say_what_to_do() {
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(matches!(
            connect_error(Engine::Docker, &denied),
            Error::Denied(message) if message.contains("docker group")
        ));
        assert!(matches!(
            connect_error(Engine::Podman, &denied),
            Error::Denied(_)
        ));
        let missing = io::Error::from(io::ErrorKind::NotFound);
        assert_eq!(
            connect_error(Engine::Podman, &missing),
            Error::Missing("Podman's socket is off.".into())
        );
        assert_eq!(
            connect_error(Engine::Docker, &missing),
            Error::Missing("Docker is not running.".into())
        );
        let other = io::Error::other("odd");
        assert_eq!(
            connect_error(Engine::Docker, &other),
            Error::Unreachable("odd".into())
        );
    }

    #[test]
    fn the_engines_message_is_kept() {
        assert_eq!(
            status_error(
                StatusCode::CONFLICT,
                br#"{"message":"container is paused"}"#
            ),
            Error::Status {
                status: 409,
                reason: "container is paused".into()
            }
        );
        assert_eq!(
            status_error(StatusCode::BAD_GATEWAY, b" plain \n"),
            Error::Status {
                status: 502,
                reason: "plain".into()
            }
        );
    }

    #[test]
    fn escaping_keeps_ids_and_names() {
        assert_eq!(escape("abc-1_2.3"), "abc-1_2.3");
        assert_eq!(
            escape(r#"{"type":["container"]}"#),
            "%7B%22type%22%3A%5B%22container%22%5D%7D"
        );
    }
}
