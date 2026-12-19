//! HTTP/1 requests to one Syncthing GUI address, over TLS when it asks for `https`.

use std::fmt::{self, Write as _};
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use cosmic_syncthing_core::Error;
use http_body_util::{BodyExt as _, Full};
use hyper::{Method, Request, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;

use crate::tls::{self, Seen};

/// Answers larger than this are refused: a large config is a few MB.
const MAX_ANSWER: usize = 32 * 1024 * 1024;
/// How much of an error's body is kept for the message.
const MAX_REASON: usize = 200;
const CONNECT: Duration = Duration::from_secs(10);

/// Where a server's GUI listens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Endpoint {
    pub tls: bool,
    /// Without brackets around an IPv6 address.
    pub host: String,
    pub port: u16,
    /// What the GUI sits under behind a proxy, without a trailing slash.
    pub prefix: String,
}

impl Endpoint {
    /// From what the user typed; `http://` when no scheme was given.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let full = if text.contains("://") {
            text.to_owned()
        } else {
            format!("http://{text}")
        };
        let uri: Uri = full
            .parse()
            .map_err(|_| format!("“{text}” is no address"))?;
        let tls = match uri.scheme_str() {
            Some("https") => true,
            Some("http") => false,
            _ => return Err("The address must start with http:// or https://".to_owned()),
        };
        let host = uri
            .host()
            .filter(|host| !host.is_empty())
            .ok_or_else(|| format!("“{text}” names no host"))?
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned();
        let port = uri.port_u16().unwrap_or(if tls { 443 } else { 80 });
        let prefix = uri.path().trim_end_matches('/').to_owned();
        Ok(Self {
            tls,
            host,
            port,
            prefix,
        })
    }

    /// The address to open in a browser.
    pub fn url(&self) -> String {
        format!(
            "{}://{}{}/",
            if self.tls { "https" } else { "http" },
            self.authority(),
            self.prefix
        )
    }

    fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn is_loopback(&self) -> bool {
        self.host == "localhost"
            || self
                .host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    }
}

/// Sends requests with the API key.
#[derive(Clone)]
pub struct Http {
    endpoint: Endpoint,
    key: Arc<str>,
    tls: Option<TlsConnector>,
    seen: Seen,
}

impl fmt::Debug for Http {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Http")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

impl Http {
    /// `pin` is the SHA-256 of the only certificate to accept, instead of those the web trusts.
    pub fn new(endpoint: Endpoint, key: &str, pin: Option<&str>) -> Self {
        let seen: Seen = Arc::new(Mutex::new(None));
        let tls = endpoint
            .tls
            .then(|| TlsConnector::from(tls::config(pin, &seen)));
        Self {
            endpoint,
            key: key.into(),
            tls,
            seen,
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Sends a request and gives back the body of a 2xx answer, within `patience`.
    pub async fn send(
        &self,
        method: Method,
        path_and_query: &str,
        json: Option<Vec<u8>>,
        patience: Duration,
    ) -> Result<Bytes, Error> {
        tokio::time::timeout(patience, self.exchange(method, path_and_query, json))
            .await
            .unwrap_or_else(|_| Err(Error::Unreachable("it took too long".to_owned())))
    }

    async fn exchange(
        &self,
        method: Method,
        path_and_query: &str,
        json: Option<Vec<u8>>,
    ) -> Result<Bytes, Error> {
        let stream = self.connect().await?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!(%error, "Syncthing connection ended");
            }
        });
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{}{path_and_query}", self.endpoint.prefix))
            .header(hyper::header::HOST, self.endpoint.authority())
            .header("X-API-Key", &*self.key)
            .header(hyper::header::ACCEPT, "application/json");
        if json.is_some() {
            request = request.header(hyper::header::CONTENT_TYPE, "application/json");
        }
        let request = request
            .body(Full::new(Bytes::from(json.unwrap_or_default())))
            .map_err(|error| Error::Protocol(error.to_string()))?;
        let response = sender
            .send_request(request)
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        let status = response.status();
        let body = http_body_util::Limited::new(response.into_body(), MAX_ANSWER)
            .collect()
            .await
            .map(http_body_util::Collected::to_bytes)
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        if status.is_success() {
            Ok(body)
        } else {
            Err(status_error(status, &body))
        }
    }

    async fn connect(&self) -> Result<Box<dyn Stream>, Error> {
        let address = (self.endpoint.host.as_str(), self.endpoint.port);
        let tcp = tokio::time::timeout(CONNECT, TcpStream::connect(address))
            .await
            .map_err(|_| Error::Unreachable("connecting took too long".to_owned()))?
            .map_err(|error| Error::Unreachable(connect_error(&error)))?;
        let Some(tls) = &self.tls else {
            return Ok(Box::new(tcp));
        };
        let name = ServerName::try_from(self.endpoint.host.clone())
            .map_err(|_| Error::Protocol(format!("“{}” is no host name", self.endpoint.host)))?;
        match tls.connect(name, tcp).await {
            Ok(stream) => Ok(Box::new(stream)),
            Err(error) => {
                let seen = self
                    .seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                Err(match seen {
                    Some(fingerprint) => Error::Untrusted { fingerprint },
                    None => Error::Unreachable(format!("TLS: {error}")),
                })
            }
        }
    }
}

fn connect_error(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => "nothing listens at the address".to_owned(),
        _ => error.to_string(),
    }
}

fn status_error(status: StatusCode, body: &[u8]) -> Error {
    if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        return Error::Unauthorized;
    }
    let text = String::from_utf8_lossy(body);
    let reason: String = text.trim().chars().take(MAX_REASON).collect();
    Error::Status {
        status: status.as_u16(),
        reason,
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
    fn an_address_without_a_scheme_is_plain_http() {
        let endpoint = Endpoint::parse(" 127.0.0.1:8384 ").unwrap();
        assert_eq!(
            endpoint,
            Endpoint {
                tls: false,
                host: "127.0.0.1".into(),
                port: 8384,
                prefix: String::new(),
            }
        );
        assert!(endpoint.is_loopback());
        assert_eq!(endpoint.url(), "http://127.0.0.1:8384/");
    }

    #[test]
    fn https_behind_a_proxy_keeps_its_path() {
        let endpoint = Endpoint::parse("https://nas.example.org/syncthing/").unwrap();
        assert!(endpoint.tls);
        assert_eq!(endpoint.port, 443);
        assert_eq!(endpoint.prefix, "/syncthing");
        assert!(!endpoint.is_loopback());
        assert_eq!(endpoint.url(), "https://nas.example.org:443/syncthing/");
    }

    #[test]
    fn ipv6_loses_its_brackets_and_gets_them_back() {
        let endpoint = Endpoint::parse("http://[::1]:8384").unwrap();
        assert_eq!(endpoint.host, "::1");
        assert!(endpoint.is_loopback());
        assert_eq!(endpoint.url(), "http://[::1]:8384/");
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(Endpoint::parse("ftp://host").is_err());
        assert!(Endpoint::parse("http://").is_err());
        assert!(Endpoint::parse("a b").is_err());
    }

    #[test]
    fn refusals_mean_a_wrong_key() {
        assert_eq!(
            status_error(StatusCode::FORBIDDEN, b"CSRF Error"),
            Error::Unauthorized
        );
        assert_eq!(
            status_error(StatusCode::NOT_FOUND, b" no such folder \n"),
            Error::Status {
                status: 404,
                reason: "no such folder".into()
            }
        );
    }

    #[test]
    fn escaping_keeps_plain_ids() {
        assert_eq!(escape("abcd-1234_x.y~"), "abcd-1234_x.y~");
        assert_eq!(escape("a b/ü"), "a%20b%2F%C3%BC");
    }
}
