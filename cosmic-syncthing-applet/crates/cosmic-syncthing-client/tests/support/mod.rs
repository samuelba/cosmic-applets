//! A made-up Syncthing that answers from the core crate's recorded answers.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

pub const KEY: &str = "made-up-key";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub key: Option<String>,
    pub body: String,
}

#[derive(Debug, Default)]
pub struct State {
    pub requests: Vec<Seen>,
    /// Answers to `/rest/events` waits, one per request; without one, it waits.
    pub events: VecDeque<String>,
    /// Answers to `/rest/events/disk` waits.
    pub disk: VecDeque<String>,
    /// Answers every request with this status instead.
    pub status: Option<u16>,
    /// Folders paused since the config was read, which Syncthing answers 404 for.
    pub paused: Vec<String>,
}

pub struct Fake {
    pub url: String,
    pub state: Arc<Mutex<State>>,
    /// The DER of the certificate it shows, when it speaks TLS.
    pub certificate: Option<Vec<u8>>,
}

impl Fake {
    pub fn requests(&self) -> Vec<Seen> {
        self.state.lock().unwrap().requests.clone()
    }

    pub fn push_events(&self, json: &str) {
        self.state.lock().unwrap().events.push_back(json.to_owned());
    }

    pub fn push_disk(&self, json: &str) {
        self.state.lock().unwrap().disk.push_back(json.to_owned());
    }

    pub fn answer_with(&self, status: u16) {
        self.state.lock().unwrap().status = Some(status);
    }

    /// Pauses a folder without saying so in the config, as if it was paused just after the
    /// config was read.
    pub fn pause_behind(&self, folder: &str) {
        self.state.lock().unwrap().paused.push(folder.to_owned());
    }
}

pub fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../cosmic-syncthing-core/tests/fixtures/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("no fixture {path}"))
}

pub async fn start() -> Fake {
    serve(None).await
}

/// One that speaks TLS with a certificate of its own making.
pub async fn start_tls() -> Fake {
    let made = rcgen::generate_simple_self_signed(vec!["syncthing".to_owned()]).unwrap();
    let der = made.cert.der().to_vec();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()));
    let provider = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(der.clone())], key)
        .unwrap();
    let mut fake = serve(Some(TlsAcceptor::from(Arc::new(config)))).await;
    fake.certificate = Some(der);
    fake
}

async fn serve(tls: Option<TlsAcceptor>) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = Arc::new(Mutex::new(State::default()));
    let shared = state.clone();
    let scheme = if tls.is_some() { "https" } else { "http" };
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let state = shared.clone();
            let tls = tls.clone();
            tokio::spawn(async move {
                let service = service_fn(move |request| answer(state.clone(), request));
                match tls {
                    Some(tls) => {
                        if let Ok(stream) = tls.accept(stream).await {
                            let _ = http1::Builder::new()
                                .serve_connection(TokioIo::new(stream), service)
                                .await;
                        }
                    }
                    None => {
                        let _ = http1::Builder::new()
                            .serve_connection(TokioIo::new(stream), service)
                            .await;
                    }
                }
            });
        }
    });
    Fake {
        url: format!("{scheme}://127.0.0.1:{port}"),
        state,
        certificate: None,
    }
}

async fn answer(
    state: Arc<Mutex<State>>,
    request: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let method = request.method().to_string();
    let path = request
        .uri()
        .path_and_query()
        .map(ToString::to_string)
        .unwrap_or_default();
    let key = request
        .headers()
        .get("X-API-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = request.into_body().collect().await.unwrap().to_bytes();
    let seen = Seen {
        method: method.clone(),
        path: path.clone(),
        key: key.clone(),
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    let (forced, mut paused) = {
        let mut state = state.lock().unwrap();
        state.requests.push(seen);
        (state.status, state.paused.clone())
    };
    // Paused in the recorded config.
    paused.push("old-stuff".to_owned());
    if let Some(status) = forced {
        return Ok(reply(status, "it broke"));
    }
    if key.as_deref() != Some(KEY) {
        return Ok(reply(403, "CSRF Error"));
    }
    if method != "GET" {
        return Ok(reply(200, ""));
    }
    let (route, query) = path.split_once('?').unwrap_or((&path, ""));
    let folder_route = matches!(route, "/rest/db/status" | "/rest/folder/errors");
    if folder_route
        && paused
            .iter()
            .any(|folder| query == format!("folder={folder}"))
    {
        return Ok(reply(404, "folder is paused"));
    }
    let body = match route {
        "/rest/system/status" => fixture("system_status"),
        "/rest/system/version" => fixture("system_version"),
        "/rest/config" => fixture("config"),
        "/rest/db/status" if query.contains("photos") => fixture("db_status_photos"),
        "/rest/db/status" if query.contains("music") => fixture("db_status_music"),
        "/rest/db/status" => fixture("db_status_docs"),
        "/rest/folder/errors" if query.contains("music") => fixture("folder_errors"),
        "/rest/folder/errors" => fixture("folder_errors_none"),
        "/rest/db/completion" => fixture("completion"),
        "/rest/system/connections" => fixture("connections"),
        "/rest/cluster/pending/devices" => fixture("pending_devices"),
        "/rest/cluster/pending/folders" => fixture("pending_folders"),
        "/rest/events/disk" if query.contains("timeout=0") => fixture("events_disk"),
        "/rest/events/disk" => wait(&state, |state| state.disk.pop_front()).await,
        "/rest/events" if query.contains("limit=1") => {
            r#"[{"id": 100, "type": "StateChanged", "data": {}}]"#.to_owned()
        }
        "/rest/events" => wait(&state, |state| state.events.pop_front()).await,
        _ => return Ok(reply(404, "not found")),
    };
    Ok(reply(200, &body))
}

/// The next queued answer, once there is one.
async fn wait(state: &Mutex<State>, next: impl Fn(&mut State) -> Option<String>) -> String {
    loop {
        if let Some(answer) = next(&mut state.lock().unwrap()) {
            return answer;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn reply(status: u16, body: &str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap())
        .header("Content-Type", "application/json")
        .body(Full::new(Bytes::from(body.to_owned())))
        .unwrap()
}
