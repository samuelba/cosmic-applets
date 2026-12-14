//! The backend against a fake tailscaled that answers on a temporary Unix socket.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use cosmic_vpn_core::{Backend as _, Command, Connection, Error, Event, Outcome, ToggleKey};
use cosmic_vpn_tailscale::Tailscale;
use futures::StreamExt as _;
use http_body_util::{BodyExt as _, Full};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};

#[derive(Debug, Clone)]
struct Seen {
    method: Method,
    path: String,
    body: Vec<u8>,
    length: Option<String>,
}

type Handler = dyn Fn(&Method, &str) -> (StatusCode, String) + Send + Sync;

struct Fake {
    _dir: tempfile::TempDir,
    socket: PathBuf,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Fake {
    fn start(
        handler: impl Fn(&Method, &str) -> (StatusCode, String) + Send + Sync + 'static,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("tailscaled.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handler: Arc<Handler> = Arc::new(handler);
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let handler = handler.clone();
                let log = log.clone();
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(
                        move |request: Request<hyper::body::Incoming>| {
                            let handler = handler.clone();
                            let log = log.clone();
                            async move {
                                assert_eq!(request.headers()["host"], "local-tailscaled.sock");
                                let method = request.method().clone();
                                let path = request
                                    .uri()
                                    .path_and_query()
                                    .unwrap()
                                    .as_str()
                                    .trim_start_matches("/localapi/v0/")
                                    .to_owned();
                                let length = request
                                    .headers()
                                    .get("content-length")
                                    .map(|value| value.to_str().unwrap().to_owned());
                                let body = request
                                    .into_body()
                                    .collect()
                                    .await
                                    .unwrap()
                                    .to_bytes()
                                    .to_vec();
                                let (status, answer) = handler(&method, &path);
                                log.lock().unwrap().push(Seen {
                                    method,
                                    path,
                                    body,
                                    length,
                                });
                                Ok::<_, std::convert::Infallible>(
                                    Response::builder()
                                        .status(status)
                                        .body(Full::new(Bytes::from(answer)))
                                        .unwrap(),
                                )
                            }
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
            seen,
        }
    }

    fn tailscale(&self) -> Tailscale {
        Tailscale::with_socket(self.socket.clone()).with_login_wait(Duration::from_secs(2))
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    fn writes(&self) -> Vec<(Method, String, Value)> {
        self.seen()
            .into_iter()
            .filter(|seen| seen.method != Method::GET)
            .map(|seen| {
                let body = serde_json::from_slice(&seen.body).unwrap_or(Value::Null);
                (seen.method, seen.path, body)
            })
            .collect()
    }
}

fn ok(json: &Value) -> (StatusCode, String) {
    (StatusCode::OK, json.to_string())
}

fn status_json(state: &str, auth_url: &str) -> Value {
    json!({
        "Version": "1.100.0-tabc",
        "BackendState": state,
        "AuthURL": auth_url,
        "Self": {"ID": "nSELF", "HostName": "laptop", "DNSName": "laptop.t.ts.net.", "TailscaleIPs": ["100.64.0.1"]},
        "CurrentTailnet": {"Name": "example.com"},
        "Peer": {
            "k": {"ID": "nEXIT", "HostName": "exit", "DNSName": "exit.t.ts.net.", "Online": true,
                  "ExitNodeOption": true, "TailscaleIPs": ["100.64.0.9"]}
        }
    })
}

fn daemon(method: &Method, path: &str) -> (StatusCode, String) {
    match (method.as_str(), path) {
        ("GET", "status") => ok(&status_json("Running", "")),
        ("GET", "prefs") => ok(&json!({"RouteAll": true, "CorpDNS": true, "ExitNodeID": "nEXIT"})),
        ("GET", "profiles/") => ok(&json!([
            {"ID": "p1", "Name": "me@example.com", "UserProfile": {"LoginName": "me@example.com"}},
            {"ID": "p2", "Name": "work@corp.com", "UserProfile": {"LoginName": "work@corp.com"}}
        ])),
        ("GET", "profiles/current") => ok(&json!({"ID": "p1"})),
        _ => (StatusCode::OK, String::new()),
    }
}

#[tokio::test]
async fn status_combines_status_prefs_and_profiles() {
    let fake = Fake::start(daemon);
    let status = fake.tailscale().status().await.unwrap();
    assert_eq!(status.connection, Connection::Connected);
    assert_eq!(status.network_name.as_deref(), Some("example.com"));
    assert_eq!(status.version.as_deref(), Some("1.100.0"));
    assert_eq!(status.selected_exit_node().unwrap().id, "nEXIT");
    assert_eq!(status.toggle(ToggleKey::AcceptDns), Some(true));
    assert_eq!(status.profiles.len(), 2);
    assert!(status.profiles.iter().any(|p| p.id == "p1" && p.active));
    assert_eq!(status.limited, None);
}

#[tokio::test]
async fn without_the_operator_the_status_is_limited() {
    let fake = Fake::start(|method, path| match path {
        "profiles/" | "profiles/current" => {
            (StatusCode::FORBIDDEN, "profiles access denied".into())
        }
        _ => daemon(method, path),
    });
    let status = fake.tailscale().status().await.unwrap();
    assert!(status.profiles.is_empty());
    let Some(Error::PermissionDenied { fix, .. }) = status.limited else {
        panic!("not limited: {:?}", status.limited);
    };
    if std::env::var("USER").is_ok_and(|user| !user.is_empty()) {
        let fix = fix.unwrap();
        assert_eq!(fix.program, "pkexec");
        assert_eq!(fix.args[1], "set");
        assert!(fix.args[2].starts_with("--operator="));
    }
}

#[tokio::test]
async fn refused_writes_ask_for_the_operator() {
    let fake = Fake::start(|method, path| match method.as_str() {
        "PATCH" => (StatusCode::FORBIDDEN, "prefs write access denied".into()),
        _ => daemon(method, path),
    });
    let error = fake.tailscale().run(Command::Disconnect).await.unwrap_err();
    assert!(matches!(error, Error::PermissionDenied { .. }), "{error:?}");
}

#[tokio::test]
async fn commands_patch_the_right_prefs() {
    let fake = Fake::start(daemon);
    let tailscale = fake.tailscale();
    for command in [
        Command::Disconnect,
        Command::SetExitNode(Some("nEXIT".into())),
        Command::SetExitNode(None),
        Command::SetToggle(ToggleKey::Ssh, true),
        Command::SetToggle(ToggleKey::ExitNodeAllowLan, false),
        Command::SwitchProfile("p 2".into()),
    ] {
        assert_eq!(tailscale.run(command).await.unwrap(), Outcome::Done);
    }
    assert_eq!(
        fake.writes(),
        [
            (
                Method::PATCH,
                "prefs".into(),
                json!({"WantRunning": false, "WantRunningSet": true})
            ),
            (
                Method::PATCH,
                "prefs".into(),
                json!({"ExitNodeID": "nEXIT", "ExitNodeIDSet": true, "ExitNodeIP": "", "ExitNodeIPSet": true})
            ),
            (
                Method::PATCH,
                "prefs".into(),
                json!({"ExitNodeID": "", "ExitNodeIDSet": true, "ExitNodeIP": "", "ExitNodeIPSet": true})
            ),
            (
                Method::PATCH,
                "prefs".into(),
                json!({"RunSSH": true, "RunSSHSet": true})
            ),
            (
                Method::PATCH,
                "prefs".into(),
                json!({"ExitNodeAllowLANAccess": false, "ExitNodeAllowLANAccessSet": true})
            ),
            (Method::POST, "profiles/p%202".into(), Value::Null),
        ]
    );
}

#[tokio::test]
async fn commands_tailscale_lacks_are_refused() {
    let fake = Fake::start(daemon);
    let tailscale = fake.tailscale();
    assert!(
        tailscale
            .run(Command::SetToggle(ToggleKey::BlockLan, true))
            .await
            .is_err()
    );
    assert!(
        tailscale
            .run(Command::SetNetwork {
                id: "x".into(),
                selected: true
            })
            .await
            .is_err()
    );
    assert!(fake.writes().is_empty());
}

#[tokio::test]
async fn connecting_when_signed_out_starts_a_login() {
    let calls = Arc::new(Mutex::new(0));
    let counter = calls.clone();
    let fake = Fake::start(move |method, path| match (method.as_str(), path) {
        ("GET", "status") => {
            let mut calls = counter.lock().unwrap();
            *calls += 1;
            // The page to visit shows up a moment after the login starts.
            let url = if *calls >= 3 {
                "https://login.tailscale.com/a/1"
            } else {
                ""
            };
            ok(&status_json("NeedsLogin", url))
        }
        _ => daemon(method, path),
    });
    let outcome = fake.tailscale().run(Command::Connect).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::OpenUrl("https://login.tailscale.com/a/1".into())
    );
    let writes: Vec<_> = fake.writes().into_iter().map(|(m, p, _)| (m, p)).collect();
    assert_eq!(
        writes,
        [
            (Method::PATCH, "prefs".into()),
            (Method::POST, "login-interactive".into())
        ]
    );
}

#[tokio::test]
async fn login_gives_up_waiting_for_a_page() {
    let fake = Fake::start(|method, path| match path {
        "status" => ok(&status_json("NeedsLogin", "")),
        _ => daemon(method, path),
    });
    let tailscale =
        Tailscale::with_socket(fake.socket.clone()).with_login_wait(Duration::from_millis(10));
    assert_eq!(tailscale.run(Command::Login).await.unwrap(), Outcome::Done);
}

#[tokio::test]
async fn connecting_when_signed_in_only_patches() {
    let fake = Fake::start(daemon);
    assert_eq!(
        fake.tailscale().run(Command::Connect).await.unwrap(),
        Outcome::Done
    );
    assert_eq!(
        fake.writes(),
        [(
            Method::PATCH,
            "prefs".into(),
            json!({"WantRunning": true, "WantRunningSet": true})
        )]
    );
}

#[tokio::test]
async fn watch_turns_notifications_into_events() {
    let fake = Fake::start(|method, path| {
        if path.starts_with("watch-ipn-bus") {
            assert!(path.ends_with("mask=18"), "{path}");
            (
                StatusCode::OK,
                "{\"State\":6}\n{\"Engine\":{}}\n{\"FilesWaiting\":{}}\n".into(),
            )
        } else {
            daemon(method, path)
        }
    });
    let events: Vec<Event> = fake.tailscale().watch().await.unwrap().collect().await;
    assert_eq!(events, [Event::Changed, Event::FilesWaiting]);
}

#[tokio::test]
async fn a_missing_daemon_is_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let tailscale = Tailscale::with_socket(dir.path().join("none.sock"));
    assert!(matches!(
        tailscale.status().await,
        Err(Error::NotRunning(_))
    ));
    assert!(matches!(tailscale.watch().await, Err(Error::NotRunning(_))));
}

#[tokio::test]
async fn daemon_errors_carry_its_message() {
    let fake = Fake::start(|_, _| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            r#"{"error":"boom"}"#.into(),
        )
    });
    assert_eq!(
        fake.tailscale().status().await.unwrap_err(),
        Error::Daemon("boom".into())
    );
    let fake = Fake::start(|_, _| (StatusCode::OK, "not json".into()));
    assert!(matches!(
        fake.tailscale().status().await,
        Err(Error::Protocol(_))
    ));
}

#[tokio::test]
async fn taildrop_lists_sends_and_saves() {
    let fake = Fake::start(|method, path| match (method.as_str(), path) {
        ("GET", "files/") => ok(&json!([{"Name": "photo.jpg", "Size": 5}])),
        ("GET", "files/photo.jpg") => (StatusCode::OK, "hello".into()),
        ("GET", "file-targets") => ok(&json!([
            {"Node": {"StableID": "nB", "Name": "bee.t.ts.net.", "Online": false}},
            {"Node": {"StableID": "nA", "Name": "a.t.ts.net.", "ComputedName": "Alpha"}}
        ])),
        _ => (StatusCode::OK, String::new()),
    });
    let tailscale = fake.tailscale();

    let files = tailscale.waiting_files().await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].name.as_str(), files[0].size), ("photo.jpg", 5));

    let targets = tailscale.file_targets().await.unwrap();
    let names: Vec<_> = targets
        .iter()
        .map(|t| (t.name.as_str(), t.online))
        .collect();
    assert_eq!(names, [("Alpha", true), ("bee", false)]);

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("my notes.txt");
    std::fs::write(&source, "some notes").unwrap();
    tailscale.send_file("nA", &source).await.unwrap();

    let downloads = dir.path().join("Downloads");
    std::fs::create_dir(&downloads).unwrap();
    std::fs::write(downloads.join("photo.jpg"), "older").unwrap();
    let saved = tailscale.save_file("photo.jpg", &downloads).await.unwrap();
    assert_eq!(saved, downloads.join("photo (1).jpg"));
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "hello");
    assert!(!downloads.join(".photo.jpg.part").exists());

    let seen = fake.seen();
    let put = seen.iter().find(|s| s.method == Method::PUT).unwrap();
    assert_eq!(put.path, "file-put/nA/my%20notes.txt");
    assert_eq!(put.body, b"some notes");
    assert_eq!(put.length.as_deref(), Some("10"));
    assert!(
        seen.iter()
            .any(|s| s.method == Method::DELETE && s.path == "files/photo.jpg")
    );

    assert!(tailscale.save_file("../evil", &downloads).await.is_err());
    assert!(
        tailscale
            .send_file("nA", &dir.path().join("missing"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_failed_download_leaves_nothing_behind() {
    let fake = Fake::start(|_, _| (StatusCode::NOT_FOUND, "no such file".into()));
    let dir = tempfile::tempdir().unwrap();
    let error = fake
        .tailscale()
        .save_file("gone.txt", dir.path())
        .await
        .unwrap_err();
    assert_eq!(error, Error::Daemon("no such file".into()));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
