//! The engine's API against a made-up engine on a temporary Unix socket.

mod support;

use cosmic_container_core::{Action, Engine, Error, Health, Kind};
use cosmic_container_engine::Api;
use futures::StreamExt as _;
use hyper::StatusCode;
use support::{BOX, Fake, WEB};

#[tokio::test]
async fn containers_are_listed_and_inspected() {
    let fake = Fake::start();
    let api = fake.api(Engine::Docker);
    assert_eq!(api.version().await.unwrap(), "29.10.2");
    let containers = api.containers().await.unwrap();
    let names: Vec<_> = containers.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["shop-web-1", "dev-box"]);
    assert_eq!(containers[0].health, Health::Unhealthy);
    assert_eq!(containers[1].kind, Kind::Distrobox);
    assert_eq!(api.engine(), Engine::Docker);
    assert_eq!(api.socket().path(), fake.socket);
}

#[tokio::test]
async fn a_container_gone_in_the_meantime_is_left_out() {
    let fake = Fake::start();
    fake.remove(BOX);
    let api = fake.api(Engine::Podman);
    let containers = api.containers().await.unwrap();
    assert_eq!(containers.len(), 1);
    assert_eq!(containers[0].engine, Engine::Podman);
    assert_eq!(api.inspect(BOX).await.unwrap(), None);
}

#[tokio::test]
async fn actions_wait_for_the_container_and_accept_no_change() {
    let fake = Fake::start();
    let api = fake.api(Engine::Docker);
    api.start(WEB).await.unwrap();
    api.stop(WEB).await.unwrap();
    api.restart(WEB).await.unwrap();
    api.start(BOX).await.unwrap();
    assert_eq!(
        fake.posts(),
        [
            format!("/containers/{WEB}/start"),
            format!("/containers/{WEB}/stop?t=10"),
            format!("/containers/{WEB}/restart?t=10"),
            format!("/containers/{BOX}/start"),
        ]
    );
}

#[tokio::test]
async fn the_engines_refusal_is_told() {
    let fake = Fake::start();
    fake.answer_with(
        &format!("/containers/{WEB}/stop?t=10"),
        StatusCode::CONFLICT,
        r#"{"message":"container is paused"}"#,
    );
    fake.remove("gone");
    let api = fake.api(Engine::Docker);
    assert_eq!(
        api.stop(WEB).await,
        Err(Error::Status {
            status: 409,
            reason: "container is paused".into()
        })
    );
    assert!(matches!(
        api.start("gone").await,
        Err(Error::Status { status: 404, .. })
    ));
    fake.answer_with("/version", StatusCode::OK, "not json");
    assert!(matches!(api.version().await, Err(Error::Protocol(_))));
}

#[tokio::test]
async fn running_containers_are_measured() {
    let fake = Fake::start();
    let api = fake.api(Engine::Docker);
    let samples = api.samples().await.unwrap();
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].0, WEB);
    assert_eq!(samples[0].1.cpus, 24);
    let path = fake
        .seen()
        .into_iter()
        .map(|(_, path)| path)
        .find(|path| path.contains("stats"))
        .unwrap();
    assert!(path.ends_with("stats?stream=false&one-shot=true"));
}

#[tokio::test]
async fn a_container_that_stops_while_measured_is_left_out() {
    let fake = Fake::start();
    fake.answer_with(
        &format!("/containers/{WEB}/stats?stream=false&one-shot=true"),
        StatusCode::CONFLICT,
        r#"{"message":"not running"}"#,
    );
    assert!(fake.api(Engine::Docker).samples().await.unwrap().is_empty());
}

#[tokio::test]
async fn disk_space_is_read() {
    let fake = Fake::start();
    let disk = fake.api(Engine::Docker).disk().await.unwrap();
    assert_eq!(disk.images.count, 64);
}

#[tokio::test]
async fn pruning_leaves_containers_and_volumes_alone() {
    let fake = Fake::start();
    assert_eq!(fake.api(Engine::Docker).prune().await.unwrap(), 1234);
    assert_eq!(fake.api(Engine::Podman).prune().await.unwrap(), 1000);
    let dangling = "/images/prune?filters=%7B%22dangling%22%3A%5B%22true%22%5D%7D";
    assert_eq!(
        fake.posts(),
        [dangling, "/build/prune", dangling].map(str::to_owned)
    );
}

#[tokio::test]
async fn events_arrive_line_by_line_whatever_the_chunks() {
    let fake = Fake::start();
    let api = fake.api(Engine::Docker);
    let mut events = Box::pin(api.events().await.unwrap());
    assert_eq!(
        fake.seen()[0].1,
        "/events?filters=%7B%22type%22%3A%5B%22container%22%5D%7D"
    );
    let lines = support::fixture("events.jsonl");
    let (first, rest) = lines.split_at(lines.len() / 2);
    assert!(fake.send_event(first));
    assert!(fake.send_event(rest));
    assert!(fake.send_event("\n"));
    let mut actions = Vec::new();
    for _ in 0..8 {
        actions.push(events.next().await.unwrap().unwrap().action);
    }
    assert_eq!(actions[0], Action::Start);
    assert_eq!(actions[7], Action::Health(Health::Healthy));
    assert!(fake.send_event("{not json}\n"));
    assert!(matches!(events.next().await, Some(Err(Error::Protocol(_)))));
    fake.end_events();
    assert!(matches!(
        events.next().await,
        Some(Err(Error::Unreachable(_)))
    ));
    assert!(events.next().await.is_none());
}

#[tokio::test]
async fn nothing_listens_on_a_missing_socket() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::new(Engine::Podman, dir.path().join("nope.sock"));
    assert_eq!(
        api.version().await,
        Err(Error::Missing("Podman's socket is off.".into()))
    );
}
