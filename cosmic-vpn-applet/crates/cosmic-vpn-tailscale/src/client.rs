//! HTTP/1 requests to tailscaled's LocalAPI over its Unix socket.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use cosmic_vpn_core::{Error, Fix};
use futures::{Stream, StreamExt as _};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt as _, BodyStream, Empty, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::UnixStream;

/// The Host tailscaled expects; it refuses others, as a guard against browsers.
const HOST: &str = "local-tailscaled.sock";
/// Answers larger than this are refused, except for downloads, which stream.
const MAX_ANSWER: usize = 64 * 1024 * 1024;

pub type Body = BoxBody<Bytes, io::Error>;

#[derive(Debug, Clone)]
pub struct Client {
    socket: PathBuf,
}

impl Client {
    pub fn new(socket: PathBuf) -> Self {
        Self { socket }
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Sends a request and checks its status: anything but 2xx becomes an [`Error`].
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        body: Body,
        length: Option<u64>,
    ) -> Result<Response<Incoming>, Error> {
        let stream = UnixStream::connect(&self.socket)
            .await
            .map_err(|error| connect_error(&error))?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|error| Error::Protocol(error.to_string()))?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!(%error, "LocalAPI connection ended");
            }
        });
        let mut request = Request::builder()
            .method(method)
            .uri(format!("http://{HOST}/localapi/v0/{path}"))
            .header(hyper::header::HOST, HOST)
            .header("Sec-Tailscale", "localapi");
        if let Some(length) = length {
            request = request.header(hyper::header::CONTENT_LENGTH, length);
        }
        let request = request
            .body(body)
            .map_err(|error| Error::Protocol(error.to_string()))?;
        let response = sender
            .send_request(request)
            .await
            .map_err(|error| Error::NotRunning(format!("Tailscale stopped answering: {error}")))?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status();
        let text = read_text(response).await.unwrap_or_default();
        Err(status_error(status, text.trim()))
    }

    pub async fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let response = self.send(Method::GET, path, empty(), None).await?;
        let bytes = read_bytes(response).await?;
        serde_json::from_slice(&bytes).map_err(|error| Error::Protocol(format!("{path}: {error}")))
    }

    pub async fn call(
        &self,
        method: Method,
        path: &str,
        json: Option<&serde_json::Value>,
    ) -> Result<Bytes, Error> {
        let body = match json {
            Some(json) => {
                full(serde_json::to_vec(json).map_err(|e| Error::Protocol(e.to_string()))?)
            }
            None => empty(),
        };
        let response = self.send(method, path, body, None).await?;
        read_bytes(response).await
    }

    /// A response body as a stream of chunks.
    pub async fn stream(
        &self,
        path: &str,
    ) -> Result<impl Stream<Item = Result<Bytes, Error>> + Send + 'static, Error> {
        let response = self.send(Method::GET, path, empty(), None).await?;
        Ok(
            BodyStream::new(response.into_body()).filter_map(|frame| async move {
                match frame {
                    Ok(frame) => frame.into_data().ok().map(Ok),
                    Err(error) => Some(Err(Error::NotRunning(format!(
                        "Tailscale stopped answering: {error}"
                    )))),
                }
            }),
        )
    }
}

pub fn empty() -> Body {
    Empty::new().map_err(|never| match never {}).boxed()
}

pub fn full(bytes: impl Into<Bytes>) -> Body {
    Full::new(bytes.into())
        .map_err(|never| match never {})
        .boxed()
}

/// A body that streams from `reader`, e.g. a file being sent.
pub fn reader_body(reader: impl tokio::io::AsyncRead + Send + Sync + 'static) -> Body {
    let stream = tokio_util::io::ReaderStream::new(reader).map(|chunk| chunk.map(Frame::data));
    http_body_util::BodyExt::boxed(StreamBody::new(stream))
}

async fn read_bytes(response: Response<Incoming>) -> Result<Bytes, Error> {
    let limited = http_body_util::Limited::new(response.into_body(), MAX_ANSWER);
    limited
        .collect()
        .await
        .map(http_body_util::Collected::to_bytes)
        .map_err(|error| Error::NotRunning(format!("Tailscale stopped answering: {error}")))
}

async fn read_text(response: Response<Incoming>) -> Result<String, Error> {
    let bytes = read_bytes(response).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn connect_error(error: &io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::PermissionDenied => Error::PermissionDenied {
            message: "This user may not talk to Tailscale.".to_owned(),
            fix: operator_fix(),
        },
        _ => Error::NotRunning(
            "Tailscale is not running. Start it with: sudo systemctl enable --now tailscaled"
                .to_owned(),
        ),
    }
}

fn status_error(status: StatusCode, text: &str) -> Error {
    if status == StatusCode::FORBIDDEN {
        return Error::PermissionDenied {
            message: "Tailscale lets only its operator change settings. Make yourself the \
                      operator to use the applet."
                .to_owned(),
            fix: operator_fix(),
        };
    }
    // Errors come as plain text, or as {"error": "..."}.
    let message = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|json| json.get("error")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| text.to_owned());
    if message.is_empty() {
        Error::Daemon(format!("Tailscale answered {status}"))
    } else {
        Error::Daemon(message)
    }
}

/// `pkexec tailscale set --operator=$USER`, which lets this user change settings.
pub fn operator_fix() -> Option<Fix> {
    let user = std::env::var("USER").ok().filter(|user| !user.is_empty())?;
    let tailscale = find_program("tailscale").unwrap_or_else(|| PathBuf::from("tailscale"));
    Some(Fix {
        label: "Make me the operator".to_owned(),
        program: "pkexec".to_owned(),
        args: vec![
            tailscale.to_string_lossy().into_owned(),
            "set".to_owned(),
            format!("--operator={user}"),
        ],
    })
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .chain([
            "/usr/bin".into(),
            "/usr/sbin".into(),
            "/usr/local/bin".into(),
        ])
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Percent-encodes one path segment.
pub fn escape(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_path_segments() {
        assert_eq!(escape("a b/c.txt"), "a%20b%2Fc.txt");
        assert_eq!(escape("ünï"), "%C3%BCn%C3%AF");
        assert_eq!(escape("plain-name_1.txt~"), "plain-name_1.txt~");
    }

    #[test]
    fn forbidden_asks_for_the_operator() {
        let error = status_error(StatusCode::FORBIDDEN, "prefs write access denied");
        assert!(matches!(error, Error::PermissionDenied { .. }));
    }

    #[test]
    fn errors_read_json_or_text() {
        assert_eq!(
            status_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                r#"{"error":"not connected"}"#
            ),
            Error::Daemon("not connected".into())
        );
        assert_eq!(
            status_error(StatusCode::BAD_REQUEST, "bad"),
            Error::Daemon("bad".into())
        );
        assert_eq!(
            status_error(StatusCode::BAD_GATEWAY, ""),
            Error::Daemon("Tailscale answered 502 Bad Gateway".into())
        );
    }

    #[test]
    fn missing_socket_means_not_running() {
        let error = connect_error(&io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(error, Error::NotRunning(_)));
        let error = connect_error(&io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(matches!(error, Error::PermissionDenied { .. }));
    }
}
