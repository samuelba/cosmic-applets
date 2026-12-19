//! Following a made-up engine: a snapshot, then its changes, usage while looking, and a new
//! snapshot after the line breaks.

mod support;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cosmic_container_core::{Engine, Error, Update};
use cosmic_container_engine::follow;
use futures::{Stream, StreamExt as _};
use support::{BOX, Fake, WEB};

const PATIENCE: Duration = Duration::from_secs(10);

async fn next(updates: &mut (impl Stream<Item = Update> + Unpin)) -> Update {
    tokio::time::timeout(PATIENCE, updates.next())
        .await
        .expect("an update in time")
        .expect("the stream goes on")
}

async fn until_events(fake: &Fake) {
    for _ in 0..200 {
        if fake.has_events() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the stream of events never opened");
}

fn event(action: &str, id: &str) -> String {
    format!(
        r#"{{"Type":"container","Action":"{action}","Actor":{{"ID":"{id}","Attributes":{{"name":"n"}}}},"time":1}}"#
    ) + "\n"
}

#[tokio::test]
async fn changes_follow_the_snapshot() {
    let fake = Fake::start();
    let looking = Arc::new(AtomicBool::new(false));
    let mut updates = Box::pin(follow(fake.api(Engine::Docker), looking));
    let Update::Snapshot {
        version,
        containers,
    } = next(&mut updates).await
    else {
        panic!("a snapshot first");
    };
    assert_eq!(version, "29.10.2");
    assert_eq!(containers.len(), 2);
    until_events(&fake).await;

    fake.send_event(&event("start", WEB));
    assert!(matches!(next(&mut updates).await, Update::Event(_)));
    assert!(matches!(next(&mut updates).await, Update::Changed(c) if c.id == WEB));

    fake.send_event(&event("exec_start: sh", WEB));
    assert!(matches!(next(&mut updates).await, Update::Event(_)));

    fake.remove(BOX);
    fake.send_event(&event("die", BOX));
    assert!(matches!(next(&mut updates).await, Update::Event(_)));
    assert!(matches!(next(&mut updates).await, Update::Removed(id) if id == BOX));

    fake.send_event(&event("destroy", WEB));
    assert!(matches!(next(&mut updates).await, Update::Event(_)));
    assert!(matches!(next(&mut updates).await, Update::Removed(id) if id == WEB));
}

#[tokio::test]
async fn usage_and_disk_are_read_while_looking() {
    let fake = Fake::start();
    let looking = Arc::new(AtomicBool::new(true));
    let mut updates = Box::pin(follow(fake.api(Engine::Docker), looking));
    assert!(matches!(next(&mut updates).await, Update::Snapshot { .. }));
    let Update::Samples(samples) = next(&mut updates).await else {
        panic!("a reading while looking");
    };
    assert_eq!(samples[0].0, WEB);
    assert!(matches!(next(&mut updates).await, Update::Disk(disk) if disk.images.count == 64));
}

#[tokio::test]
async fn a_broken_line_is_told_and_mended() {
    let fake = Fake::start();
    let looking = Arc::new(AtomicBool::new(false));
    let mut updates = Box::pin(follow(fake.api(Engine::Podman), looking));
    assert!(matches!(next(&mut updates).await, Update::Snapshot { .. }));
    until_events(&fake).await;
    fake.end_events();
    assert!(matches!(
        next(&mut updates).await,
        Update::Down(Error::Unreachable(_))
    ));
    assert!(matches!(next(&mut updates).await, Update::Snapshot { .. }));
}

#[tokio::test]
async fn a_missing_engine_is_down() {
    let dir = tempfile::tempdir().unwrap();
    let api = cosmic_container_engine::Api::new(Engine::Docker, dir.path().join("no.sock"));
    let mut updates = Box::pin(follow(api, Arc::new(AtomicBool::new(false))));
    assert_eq!(
        next(&mut updates).await,
        Update::Down(Error::Missing("Docker is not running.".into()))
    );
}
