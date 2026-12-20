//! The client against a made-up Syncthing.

mod support;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cosmic_syncthing_client::{Endpoint, Server, fingerprint, follow};
use cosmic_syncthing_core::wire::Event;
use cosmic_syncthing_core::{Error, FolderState, Update};
use futures::StreamExt as _;
use support::{Fake, KEY};

const PHONE: &str = "CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC";

fn server(fake: &Fake, key: &str, pin: Option<&str>) -> Server {
    Server::new(Endpoint::parse(&fake.url).unwrap(), key, pin)
}

#[tokio::test]
async fn a_snapshot_reads_everything_with_the_key() {
    let fake = support::start().await;
    let snapshot = server(&fake, KEY, None).snapshot().await.unwrap();
    assert_eq!(snapshot.version, "v2.0.11");
    assert_eq!(snapshot.folders.len(), 4);
    assert_eq!(snapshot.devices.len(), 2);
    let photos = snapshot
        .folders
        .iter()
        .find(|f| f.id == "photos-xyz9")
        .unwrap();
    assert_eq!(photos.summary.state, FolderState::Syncing);
    let music = snapshot
        .folders
        .iter()
        .find(|f| f.id == "music-0001")
        .unwrap();
    assert_eq!(music.errors.len(), 2);
    assert!(snapshot.devices.iter().all(|d| d.completion == Some(97.5)));
    assert_eq!(snapshot.pending.devices.len(), 1);
    assert_eq!(snapshot.recent.len(), 3);
    assert!(snapshot.connections.is_some());

    let requests = fake.requests();
    assert!(requests.iter().all(|seen| seen.key.as_deref() == Some(KEY)));
    // One status and one error list for each folder, one completion for each other device.
    let count = |route: &str| {
        requests
            .iter()
            .filter(|s| s.path.starts_with(route))
            .count()
    };
    // Paused folders have neither, as Syncthing refuses them.
    assert_eq!(count("/rest/db/status?folder="), 3);
    assert_eq!(count("/rest/folder/errors?folder="), 3);
    assert_eq!(count("/rest/db/completion?device="), 2);
    let archive = snapshot
        .folders
        .iter()
        .find(|f| f.id == "old-stuff")
        .unwrap();
    assert!(archive.paused && archive.errors.is_empty());
}

#[tokio::test]
async fn a_folder_paused_while_the_snapshot_is_taken_does_not_spoil_it() {
    let fake = support::start().await;
    fake.pause_behind("music-0001");
    let snapshot = server(&fake, KEY, None).snapshot().await.unwrap();
    let music = snapshot
        .folders
        .iter()
        .find(|f| f.id == "music-0001")
        .unwrap();
    assert!(music.errors.is_empty());
    assert_eq!(music.summary, cosmic_syncthing_core::Summary::default());
    assert_eq!(snapshot.folders.len(), 4);
}

#[tokio::test]
async fn a_wrong_key_is_told_apart() {
    let fake = support::start().await;
    let error = server(&fake, "wrong", None).check().await.unwrap_err();
    assert_eq!(error, Error::Unauthorized);
    assert_eq!(
        server(&fake, KEY, None).check().await.unwrap(),
        "AAAAAAA-AAAAAAA-AAAAAAA-AAAAAAA-AAAAAAA-AAAAAAA-AAAAAAA-AAAAAAA"
    );
}

#[tokio::test]
async fn other_failures_keep_their_reason() {
    let fake = support::start().await;
    fake.answer_with(500);
    let error = server(&fake, KEY, None).check().await.unwrap_err();
    assert_eq!(
        error,
        Error::Status {
            status: 500,
            reason: "it broke".into()
        }
    );
}

#[tokio::test]
async fn nothing_listening_is_unreachable() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let endpoint = Endpoint::parse(&format!("127.0.0.1:{port}")).unwrap();
    let error = Server::new(endpoint, KEY, None).check().await.unwrap_err();
    assert!(matches!(error, Error::Unreachable(_)), "{error:?}");
}

#[tokio::test]
async fn actions_send_what_syncthing_expects() {
    let fake = support::start().await;
    let server = server(&fake, KEY, None);
    server.pause_folder("docs-abc12", true).await.unwrap();
    server.pause_device(PHONE, false).await.unwrap();
    server.pause_all(true).await.unwrap();
    server.pause_all(false).await.unwrap();
    server.rescan(Some("odd id/1")).await.unwrap();
    server.rescan(None).await.unwrap();
    let sent: Vec<(String, String, String)> = fake
        .requests()
        .into_iter()
        .map(|seen| (seen.method, seen.path, seen.body))
        .collect();
    let device_path = format!("/rest/config/devices/{PHONE}");
    let expected = [
        (
            "PATCH",
            "/rest/config/folders/docs-abc12",
            r#"{"paused":true}"#,
        ),
        ("PATCH", device_path.as_str(), r#"{"paused":false}"#),
        ("POST", "/rest/system/pause", ""),
        ("POST", "/rest/system/resume", ""),
        ("POST", "/rest/db/scan?folder=odd%20id%2F1", ""),
        ("POST", "/rest/db/scan", ""),
    ];
    let expected: Vec<(String, String, String)> = expected
        .iter()
        .map(|(m, p, b)| ((*m).to_owned(), (*p).to_owned(), (*b).to_owned()))
        .collect();
    assert_eq!(sent, expected);
}

#[tokio::test]
async fn an_unknown_certificate_is_shown_and_can_be_pinned() {
    let fake = support::start_tls().await;
    let shown = fingerprint(fake.certificate.as_deref().unwrap());

    let error = server(&fake, KEY, None).check().await.unwrap_err();
    assert_eq!(
        error,
        Error::Untrusted {
            fingerprint: shown.clone()
        }
    );
    let pinned = server(&fake, KEY, Some(&shown.to_lowercase()));
    assert!(pinned.check().await.is_ok());

    let other = fingerprint(b"another certificate");
    let error = server(&fake, KEY, Some(&other)).check().await.unwrap_err();
    assert_eq!(error, Error::Untrusted { fingerprint: shown });
}

async fn next(updates: &mut (impl futures::Stream<Item = Update> + Unpin)) -> Update {
    tokio::time::timeout(Duration::from_secs(5), updates.next())
        .await
        .expect("an update in time")
        .expect("the stream goes on")
}

#[tokio::test]
async fn following_turns_events_into_updates() {
    let fake = support::start().await;
    fake.push_events(&support::fixture("events"));
    let looking = Arc::new(AtomicBool::new(false));
    let mut updates = Box::pin(follow(server(&fake, KEY, None), looking));

    let Update::Snapshot(snapshot) = next(&mut updates).await else {
        panic!("the snapshot comes first");
    };
    assert_eq!(snapshot.folders.len(), 4);

    let mut seen = Vec::new();
    loop {
        match next(&mut updates).await {
            // ConfigSaved: a new snapshot.
            Update::Snapshot(_) => break,
            update => seen.push(update),
        }
    }
    assert!(matches!(
        &seen[0],
        Update::Event(Event::StateChanged { folder, state: FolderState::Scanning })
            if folder == "docs-abc12"
    ));
    assert!(seen.iter().any(|update| matches!(
        update,
        Update::Completion { device, completion, .. } if device == PHONE && (*completion - 97.5).abs() < f64::EPSILON
    )));
    assert!(
        seen.iter()
            .any(|update| matches!(update, Update::Pending(pending) if pending.devices.len() == 1))
    );
    assert!(!seen.iter().any(|update| matches!(update, Update::Down(_))));
    assert!(
        fake.requests()
            .iter()
            .any(|seen| seen.path.contains("since=100&"))
    );
}

#[tokio::test]
async fn a_new_count_of_pull_errors_reads_the_errors_again() {
    let fake = support::start().await;
    let summary = |id: u64, pull_errors: u64| {
        format!(
            r#"{{"id": {id}, "type": "FolderSummary", "data": {{"folder": "music-0001",
                "summary": {{"pullErrors": {pull_errors}, "state": "idle"}}}}}}"#
        )
    };
    fake.push_events(&format!("[{}, {}]", summary(101, 2), summary(102, 1)));
    let looking = Arc::new(AtomicBool::new(false));
    let mut updates = Box::pin(follow(server(&fake, KEY, None), looking));
    assert!(matches!(next(&mut updates).await, Update::Snapshot(_)));

    let pull_errors = |update: Update| match update {
        Update::Event(Event::FolderSummary { summary, .. }) => summary.pull_errors,
        update => panic!("a summary, not {update:?}"),
    };
    assert_eq!(pull_errors(next(&mut updates).await), 2);
    assert_eq!(pull_errors(next(&mut updates).await), 1);
    let Update::FolderErrors { folder, errors } = next(&mut updates).await else {
        panic!("the errors are read again");
    };
    assert_eq!(folder, "music-0001");
    assert_eq!(errors.len(), 2);
    let reads = fake
        .requests()
        .iter()
        .filter(|seen| seen.path == "/rest/folder/errors?folder=music-0001")
        .count();
    assert_eq!(reads, 2);
}

#[tokio::test]
async fn new_disk_events_arrive_as_changes() {
    let fake = support::start().await;
    fake.push_disk(
        r#"[{"id": 10, "time": "2026-12-19T10:01:00+01:00", "type": "RemoteChangeDetected",
            "data": {"action": "modified", "folder": "docs-abc12", "path": "a.txt",
                     "type": "file", "modifiedBy": "BBBBBBB"}}]"#,
    );
    let looking = Arc::new(AtomicBool::new(false));
    let mut updates = Box::pin(follow(server(&fake, KEY, None), looking));
    assert!(matches!(next(&mut updates).await, Update::Snapshot(_)));
    let Update::Changes(changes) = next(&mut updates).await else {
        panic!("the change comes next");
    };
    assert_eq!(changes[0].path, "a.txt");
    assert!(
        fake.requests()
            .iter()
            .any(|seen| seen.path.starts_with("/rest/events/disk?since=9&"))
    );
}

#[tokio::test]
async fn a_refused_key_is_reported_while_following() {
    let fake = support::start().await;
    let looking = Arc::new(AtomicBool::new(true));
    let mut updates = Box::pin(follow(server(&fake, "wrong", None), looking));
    assert_eq!(next(&mut updates).await, Update::Down(Error::Unauthorized));
}
