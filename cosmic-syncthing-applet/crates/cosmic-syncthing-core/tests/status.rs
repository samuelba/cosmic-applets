//! What a server amounts to, and the order of its folders.

use cosmic_syncthing_core::{
    Connection, Device, Folder, FolderState, Link, ServerState, Status, Summary, overall,
};

fn folder(id: &str, state: FolderState) -> Folder {
    Folder {
        id: id.to_owned(),
        label: id.to_owned(),
        summary: Summary {
            state,
            global_bytes: 1000,
            ..Summary::default()
        },
        ..Folder::default()
    }
}

fn device(id: &str, connected: bool) -> Device {
    Device {
        id: id.to_owned(),
        connection: connected.then(|| Connection {
            address: "192.0.2.1:22000".into(),
            kind: "tcp-client".into(),
            local: true,
            client_version: "v2".into(),
        }),
        ..Device::default()
    }
}

fn server(folders: Vec<Folder>, devices: Vec<Device>) -> ServerState {
    ServerState {
        link: Link::Online,
        folders,
        devices,
        ..ServerState::default()
    }
}

#[test]
fn an_idle_server_is_up_to_date() {
    let state = server(
        vec![folder("a", FolderState::Idle)],
        vec![device("x", true)],
    );
    assert_eq!(state.status(&[]), Status::Idle);
    assert_eq!(state.summary(&[]), "Up to date");
}

#[test]
fn errors_come_before_syncing() {
    let mut broken = folder("b", FolderState::Idle);
    broken.summary.pull_errors = 3;
    let mut syncing = folder("s", FolderState::Syncing);
    syncing.summary.need_bytes = 250;
    let state = server(vec![syncing, broken], vec![device("x", true)]);
    assert_eq!(state.status(&[]), Status::Error);
    assert_eq!(state.summary(&[]), "A folder has errors");

    let hidden = ["b".to_owned()];
    assert_eq!(state.status(&hidden), Status::Syncing);
    assert_eq!(state.summary(&hidden), "Syncing 75 % · 250 B left");
}

#[test]
fn several_broken_folders_are_counted() {
    let state = server(
        vec![
            folder("a", FolderState::Error),
            folder("b", FolderState::Error),
        ],
        vec![],
    );
    assert_eq!(state.summary(&[]), "2 folders have errors");
}

#[test]
fn paused_folders_do_not_count() {
    let mut paused = folder("p", FolderState::Error);
    paused.paused = true;
    let state = server(vec![paused], vec![device("x", true)]);
    assert_eq!(state.status(&[]), Status::Paused);
    assert_eq!(state.summary(&[]), "Paused");
}

#[test]
fn scanning_is_told_and_syncing_without_numbers_too() {
    let state = server(vec![folder("a", FolderState::ScanWaiting)], vec![]);
    assert_eq!(state.status(&[]), Status::Scanning);
    assert_eq!(state.summary(&[]), "Scanning");
    let state = server(vec![folder("a", FolderState::SyncPreparing)], vec![]);
    assert_eq!(state.summary(&[]), "Syncing");
}

#[test]
fn paused_devices_and_absent_devices_differ() {
    let mut x = device("x", false);
    x.paused = true;
    let state = server(vec![folder("a", FolderState::Idle)], vec![x]);
    assert_eq!(state.status(&[]), Status::Paused);
    let state = server(
        vec![folder("a", FolderState::Idle)],
        vec![device("x", false)],
    );
    assert_eq!(state.status(&[]), Status::Disconnected);
    assert_eq!(state.summary(&[]), "No device is connected");
}

#[test]
fn the_panel_shows_the_worst() {
    assert_eq!(overall([]), None);
    assert_eq!(
        overall([Status::Idle, Status::Unreachable, Status::Syncing]),
        Some(Status::Syncing)
    );
    assert_eq!(
        overall([Status::Paused, Status::Error]),
        Some(Status::Error)
    );
    assert!(Status::Unreachable > Status::Paused);
}

#[test]
fn folders_that_need_attention_come_first() {
    let mut paused = folder("archive", FolderState::Idle);
    paused.paused = true;
    let mut waiting = folder("waiting", FolderState::Idle);
    waiting.summary.need_items = 2;
    let state = server(
        vec![
            folder("beta", FolderState::Idle),
            paused,
            folder("Alpha", FolderState::Idle),
            folder("syncing", FolderState::Syncing),
            folder("broken", FolderState::Error),
            waiting,
        ],
        vec![],
    );
    let names = |folders: Vec<&Folder>| -> Vec<String> {
        folders.iter().map(|folder| folder.id.clone()).collect()
    };
    assert_eq!(
        names(state.listed_folders(&[], false)),
        ["broken", "syncing", "waiting", "Alpha", "archive", "beta"]
    );
    assert_eq!(
        names(state.listed_folders(&["broken".to_owned()], true)),
        ["syncing", "waiting"]
    );
}

#[test]
fn connected_devices_come_first() {
    let mut named = device("zzz", false);
    named.name = "Alpha".into();
    let state = server(
        vec![],
        vec![named, device("bbb", true), device("aaa", false)],
    );
    let ids: Vec<&str> = state
        .listed_devices()
        .iter()
        .map(|device| device.id.as_str())
        .collect();
    assert_eq!(ids, ["bbb", "aaa", "zzz"]);
}
