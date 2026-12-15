//! The few things the providers need from HTTP: a GET that keeps the error's text and says how
//! long the answer stays fresh.

use std::time::Duration;

use crate::{Error, UnixTime};

const TIMEOUT: Duration = Duration::from_secs(20);
/// Answers larger than this are refused: the largest expected one is under 1 MB.
const MAX_BODY: u64 = 8 * 1024 * 1024;
/// How much of an error's body is kept for the message.
const MAX_REASON: usize = 200;

#[derive(Debug, Clone)]
pub struct Client {
    agent: ureq::Agent,
    service: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub body: Vec<u8>,
    /// Until when the service says this answer is the newest, from its `Expires` header.
    pub expires: Option<UnixTime>,
    pub etag: Option<String>,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl Client {
    /// A client for one service, named in its errors. `user_agent` says which applet asks.
    pub fn new(service: &'static str, user_agent: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(user_agent)
            // The services explain their errors in the body.
            .http_status_as_error(false)
            .build()
            .into();
        Self { agent, service }
    }

    pub fn service(&self) -> &'static str {
        self.service
    }

    pub fn get(&self, url: &str) -> Result<Response, Error> {
        self.get_if_changed(url, None)?
            .ok_or_else(|| Error::Status {
                service: self.service.to_owned(),
                status: 304,
                reason: String::new(),
            })
    }

    /// Like [`Client::get`], but `None` when the service still has what `etag` names.
    pub fn get_if_changed(&self, url: &str, etag: Option<&str>) -> Result<Option<Response>, Error> {
        let mut request = self.agent.get(url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let mut response = request.call().map_err(|error| self.network(&error))?;
        let status = response.status().as_u16();
        if status == 304 && etag.is_some() {
            return Ok(None);
        }
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        let expires = header("expires").as_deref().and_then(http_date);
        let etag = header("etag");
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .map_err(|error| self.network(&error))?;
        if !(200..300).contains(&status) {
            return Err(Error::Status {
                service: self.service.to_owned(),
                status,
                reason: reason(&body),
            });
        }
        Ok(Some(Response {
            body,
            expires,
            etag,
        }))
    }

    fn network(&self, error: &ureq::Error) -> Error {
        Error::Network {
            service: self.service.to_owned(),
            reason: error.to_string(),
        }
    }
}

/// What an error's body says: the message of a JSON error when there is one, or its first line.
fn reason(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let text = ["\"reason\":\"", "\"msg\":\""]
        .iter()
        .find_map(|key| {
            let rest = &text[text.find(key)? + key.len()..];
            Some(&rest[..rest.find('"')?])
        })
        .unwrap_or_else(|| text.lines().next().unwrap_or_default());
    text.chars().take(MAX_REASON).collect()
}

/// The time an HTTP date such as `Tue, 15 Dec 2026 14:52:48 GMT` names.
fn http_date(value: &str) -> Option<UnixTime> {
    jiff::fmt::rfc2822::DateTimeParser::new()
        .parse_timestamp(value)
        .ok()
        .map(jiff::Timestamp::as_second)
}

/// Percent-encodes a value for a URL's query.
pub fn encode(value: &str) -> String {
    use std::fmt::Write as _;
    value.bytes().fold(String::new(), |mut encoded, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
        encoded
    })
}

/// A web server on this machine that gives each request the next of the answers it was started
/// with, for the providers' tests.
#[doc(hidden)]
pub mod fake {
    use std::fmt::Write as _;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[derive(Debug, Clone, Default)]
    pub struct Answer {
        pub status: u16,
        pub headers: Vec<(&'static str, String)>,
        pub body: Vec<u8>,
    }

    impl Answer {
        pub fn ok(body: impl Into<Vec<u8>>) -> Self {
            Self {
                status: 200,
                headers: Vec::new(),
                body: body.into(),
            }
        }

        pub fn status(status: u16, body: impl Into<Vec<u8>>) -> Self {
            Self {
                status,
                headers: Vec::new(),
                body: body.into(),
            }
        }

        #[must_use]
        pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
            self.headers.push((name, value.into()));
            self
        }
    }

    /// What a request asked for: its path with the query, and its headers in lower case.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Request {
        pub path: String,
        pub headers: Vec<String>,
    }

    #[derive(Debug)]
    pub struct Server {
        pub url: String,
        requests: mpsc::Receiver<Request>,
    }

    impl Server {
        /// Starts a server that answers one request for each of `answers`, in order.
        pub fn start(answers: Vec<Answer>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
            let url = format!("http://{}", listener.local_addr().expect("an address"));
            let (seen, requests) = mpsc::channel();
            std::thread::spawn(move || {
                for answer in answers {
                    let Ok((stream, _)) = listener.accept() else {
                        return;
                    };
                    let mut reader = BufReader::new(stream);
                    let mut lines = Vec::new();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                            break;
                        }
                        lines.push(line.trim().to_owned());
                    }
                    let path = lines
                        .first()
                        .and_then(|line| line.split(' ').nth(1))
                        .unwrap_or_default()
                        .to_owned();
                    let headers = lines.iter().skip(1).map(|l| l.to_lowercase()).collect();
                    let _ = seen.send(Request { path, headers });
                    let mut head = format!(
                        "HTTP/1.1 {} Fake\r\ncontent-length: {}\r\nconnection: close\r\n",
                        answer.status,
                        answer.body.len()
                    );
                    for (name, value) in &answer.headers {
                        let _ = write!(head, "{name}: {value}\r\n");
                    }
                    head.push_str("\r\n");
                    let mut stream = reader.into_inner();
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&answer.body);
                }
            });
            Self { url, requests }
        }

        /// The requests answered so far.
        pub fn requests(&self) -> Vec<Request> {
            self.requests.try_iter().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Answer, Server};
    use super::*;

    fn client() -> Client {
        Client::new("Fake", "cosmic-weather-applet/test")
    }

    #[test]
    fn an_answer_comes_with_its_freshness() {
        let server = Server::start(vec![
            Answer::ok("hello")
                .header("Expires", "Tue, 15 Dec 2026 14:52:48 GMT")
                .header("ETag", "\"abc\""),
        ]);
        let response = client().get(&format!("{}/a?b=c", server.url)).unwrap();
        assert_eq!(response.text(), "hello");
        assert_eq!(response.expires, Some(1_797_346_368));
        assert_eq!(response.etag.as_deref(), Some("\"abc\""));
        let requests = server.requests();
        assert_eq!(requests[0].path, "/a?b=c");
        assert!(
            requests[0]
                .headers
                .contains(&"user-agent: cosmic-weather-applet/test".to_owned())
        );
    }

    #[test]
    fn an_unchanged_answer_is_not_sent_again() {
        let server = Server::start(vec![
            Answer::status(304, ""),
            Answer::ok("new").header("ETag", "\"def\""),
            Answer::status(304, ""),
        ]);
        let client = client();
        assert_eq!(
            client.get_if_changed(&server.url, Some("\"abc\"")).unwrap(),
            None
        );
        let changed = client
            .get_if_changed(&server.url, Some("\"abc\""))
            .unwrap()
            .unwrap();
        assert_eq!(changed.text(), "new");
        assert!(matches!(
            client.get(&server.url),
            Err(Error::Status { status: 304, .. })
        ));
        let requests = server.requests();
        assert!(
            requests[0]
                .headers
                .contains(&"if-none-match: \"abc\"".to_owned())
        );
    }

    #[test]
    fn errors_keep_what_the_service_says() {
        let server = Server::start(vec![
            Answer::status(404, r#"{"msg":"PLZ not found","statusCode":null}"#),
            Answer::status(
                400,
                r#"{"error":true,"reason":"Latitude must be in range"}"#,
            ),
            Answer::status(502, "Bad Gateway\nmore"),
            Answer::status(500, ""),
        ]);
        let reasons: Vec<_> = (0..4)
            .map(|_| match client().get(&server.url) {
                Err(Error::Status { status, reason, .. }) => (status, reason),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            reasons,
            [
                (404, "PLZ not found".to_owned()),
                (400, "Latitude must be in range".to_owned()),
                (502, "Bad Gateway".to_owned()),
                (500, String::new()),
            ]
        );
    }

    #[test]
    fn a_service_that_is_down_is_a_network_error() {
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let error = client()
            .get(&format!("http://127.0.0.1:{port}"))
            .unwrap_err();
        assert!(error.is_offline(), "{error}");
        assert_eq!(client().service(), "Fake");
    }

    #[test]
    fn dates_and_queries_are_read_and_written_as_http_has_them() {
        assert_eq!(http_date("Thu, 01 Jan 1970 00:01:00 GMT"), Some(60));
        assert_eq!(http_date("0"), None);
        assert_eq!(encode("Zürich Nord/8052"), "Z%C3%BCrich%20Nord%2F8052");
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
    }
}
