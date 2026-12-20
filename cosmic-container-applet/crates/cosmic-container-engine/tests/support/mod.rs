//! A made-up engine that answers on a temporary Unix socket with the core crate's fixtures.

#![allow(dead_code)]

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use cosmic_container_core::Engine;
use cosmic_container_engine::Api;
use futures::StreamExt as _;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::Frame;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::sync::mpsc;

pub const WEB: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
pub const BOX: &str = "f00dbabef00dbabef00dbabef00dbabef00dbabef00dbabef00dbabef00dbabe";

type Body = BoxBody<Bytes, Infallible>;

pub fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../cosmic-container-core/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[derive(Default)]
struct Shared {
    seen: Vec<(Method, String)>,
    /// Where the events of the stream that is open now go.
    events: Option<mpsc::UnboundedSender<Bytes>>,
    /// Containers that no longer exist.
    gone: Vec<String>,
    /// Answers in place of the usual ones, by path.
    overrides: Vec<(String, StatusCode, String)>,
}

pub struct Fake {
    _dir: tempfile::TempDir,
    pub socket: PathBuf,
    shared: Arc<Mutex<Shared>>,
}

impl Fake {
    pub fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("engine.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let state = shared.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let state = state.clone();
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(
                        move |request: Request<hyper::body::Incoming>| {
                            let state = state.clone();
                            async move { Ok::<_, Infallible>(answer(&state, &request)) }
                        },
                    );
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Self {
            _dir: dir,
            socket,
            shared,
        }
    }

    pub fn api(&self, engine: Engine) -> Api {
        Api::new(engine, self.socket.clone())
    }

    pub fn seen(&self) -> Vec<(Method, String)> {
        self.shared.lock().unwrap().seen.clone()
    }

    pub fn posts(&self) -> Vec<String> {
        self.seen()
            .into_iter()
            .filter(|(method, _)| method == Method::POST)
            .map(|(_, path)| path)
            .collect()
    }

    /// Sends bytes on the open stream of events; false when none is open.
    pub fn send_event(&self, bytes: &str) -> bool {
        let shared = self.shared.lock().unwrap();
        shared
            .events
            .as_ref()
            .is_some_and(|events| events.send(Bytes::from(bytes.to_owned())).is_ok())
    }

    pub fn has_events(&self) -> bool {
        self.shared.lock().unwrap().events.is_some()
    }

    /// Ends the stream of events, as when the engine restarts.
    pub fn end_events(&self) {
        self.shared.lock().unwrap().events = None;
    }

    pub fn remove(&self, id: &str) {
        self.shared.lock().unwrap().gone.push(id.to_owned());
    }

    pub fn answer_with(&self, path: &str, status: StatusCode, body: &str) {
        self.shared
            .lock()
            .unwrap()
            .overrides
            .push((path.to_owned(), status, body.to_owned()));
    }
}

fn full(status: StatusCode, body: impl Into<Bytes>) -> Response<Body> {
    Response::builder()
        .status(status)
        .body(Full::new(body.into()).boxed())
        .unwrap()
}

fn answer(state: &Mutex<Shared>, request: &Request<hyper::body::Incoming>) -> Response<Body> {
    assert_eq!(request.headers()["host"], "localhost");
    let method = request.method().clone();
    let path = request.uri().path_and_query().unwrap().as_str().to_owned();
    let mut shared = state.lock().unwrap();
    shared.seen.push((method.clone(), path.clone()));
    if let Some((_, status, body)) = shared.overrides.iter().find(|(p, ..)| *p == path) {
        return full(*status, body.clone());
    }
    let gone = |id: &str| shared.gone.iter().any(|gone| gone == id);
    let ok = |name: &str| full(StatusCode::OK, fixture(name));
    let missing = || full(StatusCode::NOT_FOUND, r#"{"message":"No such container"}"#);
    let segments: Vec<&str> = path
        .split('?')
        .next()
        .unwrap()
        .trim_start_matches('/')
        .split('/')
        .collect();
    match (method, segments.as_slice()) {
        (Method::GET, ["version"]) => full(
            StatusCode::OK,
            r#"{"Version":"29.10.2","ApiVersion":"1.57"}"#,
        ),
        (Method::GET, ["containers", "json"]) if path.contains("running") => {
            full(StatusCode::OK, format!(r#"[{{"Id":"{WEB}"}}]"#))
        }
        (Method::GET, ["containers", "json"]) => ok("containers.json"),
        (Method::GET, ["containers", id, "json"]) if gone(id) => missing(),
        (Method::GET, ["containers", WEB, "json"]) => ok("inspect_web.json"),
        (Method::GET, ["containers", BOX, "json"]) => ok("inspect_box.json"),
        (Method::GET, ["containers", WEB, "stats"]) => ok("stats.json"),
        (Method::POST, ["containers", BOX, "start"]) => full(StatusCode::NOT_MODIFIED, ""),
        (Method::POST, ["containers", id, _]) if !gone(id) => full(StatusCode::NO_CONTENT, ""),
        (Method::GET, ["system", "df"]) => ok("df_docker.json"),
        (Method::POST, ["images", "prune"]) => full(
            StatusCode::OK,
            r#"{"ImagesDeleted":null,"SpaceReclaimed":1000}"#,
        ),
        (Method::POST, ["build", "prune"]) => full(
            StatusCode::OK,
            r#"{"CachesDeleted":[],"SpaceReclaimed":234}"#,
        ),
        (Method::GET, ["events"]) => {
            let (sender, mut receiver) = mpsc::unbounded_channel::<Bytes>();
            shared.events = Some(sender);
            let frames = futures::stream::poll_fn(move |context| receiver.poll_recv(context))
                .map(|bytes| Ok(Frame::data(bytes)));
            Response::new(BodyExt::boxed(StreamBody::new(frames)))
        }
        _ => missing(),
    }
}
