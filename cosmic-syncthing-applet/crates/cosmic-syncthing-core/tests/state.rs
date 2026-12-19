//! A server's state from recorded answers, and how events change it.

use std::collections::HashMap;

use cosmic_syncthing_core::wire::{self, Event, Parts, RawEvent};
use cosmic_syncthing_core::{
    ChangeAction, Connections, Error, FileError, FolderKind, FolderState, Link, Pending, Route,
    ServerState, Status, Summary, Update, format,
};

const LAPTOP: &str = "BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB";
const PHONE: &str = "CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC-CCCCCCC";

macro_rules! fixture {
    ($name:literal) => {
        wire::parse($name, include_bytes!(concat!("fixtures/", $name, ".json"))).unwrap()
    };
}

fn parts() -> Parts {
    Parts {
        status: fixture!("system_status"),
        version: fixture!("system_version"),
        config: fixture!("config"),
        summaries: HashMap::from([
            ("docs-abc12".to_owned(), fixture!("db_status_docs")),
            ("photos-xyz9".to_owned(), fixture!("db_status_photos")),
            ("music-0001".to_owned(), fixture!("db_status_music")),
        ]),
        errors: HashMap::from([
            ("music-0001".to_owned(), fixture!("folder_errors")),
            ("docs-abc12".to_owned(), fixture!("folder_errors_none")),
        ]),
        connections: Some(fixture!("connections")),
        completions: HashMap::from([(LAPTOP.to_owned(), fixture!("completion"))]),
        pending_devices: fixture!("pending_devices"),
        pending_folders: fixture!("pending_folders"),
        disk: fixture!("events_disk"),
    }
}

fn state() -> ServerState {
    ServerState::default().apply(Update::Snapshot(Box::new(parts().into_snapshot())))
}

fn events() -> Vec<Event> {
    let raw: Vec<RawEvent> = fixture!("events");
    raw.into_iter().map(Event::from).collect()
}

fn later() -> Connections {
    let answer: wire::SystemConnections = fixture!("connections_later");
    answer.into()
}

#[test]
fn a_snapshot_names_everything_but_this_device() {
    let state = state();
    assert_eq!(state.link, Link::Online);
    assert_eq!(state.version, "v2.0.11");
    assert_eq!(state.devices.len(), 2);
    assert!(state.device(&state.my_id).is_none());

    let docs = state.folder("docs-abc12").unwrap();
    assert_eq!(docs.name(), "Documents");
    assert_eq!(docs.devices, [LAPTOP]);
    assert_eq!(docs.summary.state, FolderState::Idle);
    assert!(docs.errors.is_empty());

    let music = state.folder("music-0001").unwrap();
    assert_eq!(music.name(), "music-0001");
    assert_eq!(music.kind, FolderKind::SendOnly);
    assert_eq!(music.errors.len(), 2);
    assert_eq!(music.summary.pull_errors, 2);

    let photos = state.folder("photos-xyz9").unwrap();
    assert_eq!(photos.kind, FolderKind::ReceiveOnly);
    assert_eq!(photos.summary.need_items, 21);
    assert_eq!(photos.progress(), Some(0.75));
    assert!(state.folder("old-stuff").unwrap().paused);
}

#[test]
fn devices_know_their_connection_and_completion() {
    let state = state();
    let laptop = state.device(LAPTOP).unwrap();
    assert_eq!(laptop.name(), "laptop");
    assert_eq!(laptop.completion, Some(97.5));
    assert_eq!(laptop.need_bytes, 134_217_728);
    assert_eq!(laptop.connection.as_ref().unwrap().route(), Route::Lan);

    let phone = state.device(PHONE).unwrap();
    assert_eq!(phone.name(), "CCCCCCC");
    assert!(!phone.connected());
    assert_eq!(state.rates.down, 0.0);
    assert!(state.traffic.is_some());
}

#[test]
fn rates_come_from_two_readings() {
    let state = state().apply(Update::Connections(later()));
    assert_eq!(state.rates.down, 1_048_576.0);
    assert_eq!(state.rates.up, 0.0);
    let phone = state.device(PHONE).unwrap();
    assert_eq!(phone.connection.as_ref().unwrap().route(), Route::Relay);
    assert_eq!(format::rate(state.rates.down), "1.0 MiB/s");

    let backwards = state.apply(Update::Connections(Connections {
        total: state.traffic.unwrap(),
        devices: Vec::new(),
    }));
    assert_eq!(backwards.rates.down, 0.0);
    assert!(backwards.devices.iter().all(|device| !device.connected()));
}

#[test]
fn pending_requests_are_sorted_and_labelled() {
    let state = state();
    let device = &state.pending.devices[0];
    assert_eq!(device.name, "tablet");
    assert_eq!(device.address, "192.168.1.44:22000");
    let folder = &state.pending.folders[0];
    assert_eq!(
        (folder.id.as_str(), folder.label.as_str()),
        ("shared-777", "Shared")
    );
    assert_eq!(folder.offered_by, [LAPTOP]);
}

#[test]
fn recent_changes_are_newest_first_and_name_who_made_them() {
    let state = state();
    let ids: Vec<u64> = state.recent.iter().map(|change| change.id).collect();
    assert_eq!(ids, [9, 8, 7]);
    let deleted = &state.recent[1];
    assert!(deleted.local && deleted.directory);
    assert_eq!(deleted.action, ChangeAction::Deleted);
    let added = &state.recent[2];
    assert_eq!(added.action, ChangeAction::Added);
    assert_eq!(state.device_name(&added.by), Some("CCCCCCC"));
    assert_eq!(state.device_name("AAAAAAA"), Some("This device"));
    assert_eq!(state.device_name(""), None);

    let again: Vec<RawEvent> = fixture!("events_disk");
    let changes = again
        .into_iter()
        .filter_map(RawEvent::into_change)
        .collect();
    assert_eq!(state.apply(Update::Changes(changes)).recent.len(), 3);
}

#[test]
fn recent_changes_are_capped() {
    let state = state();
    let template = state.recent[0].clone();
    let many = (100..200)
        .map(|id| cosmic_syncthing_core::Change {
            id,
            ..template.clone()
        })
        .collect();
    let state = state.apply(Update::Changes(many));
    assert_eq!(state.recent.len(), cosmic_syncthing_core::state::RECENT);
    assert_eq!(state.recent[0].id, 199);
}

#[test]
fn events_change_folders_and_devices() {
    let events = events();
    assert_eq!(events.len(), 13);
    let mut state = state();
    let steps: Vec<ServerState> = events
        .into_iter()
        .map(|event| {
            state = state.apply(Update::Event(event));
            state.clone()
        })
        .collect();

    let docs = |step: usize| steps[step].folder("docs-abc12").unwrap().clone();
    assert_eq!(docs(0).summary.state, FolderState::Scanning);
    assert_eq!(docs(2).errors[0].path, "big.iso");

    let photos = steps[1].folder("photos-xyz9").unwrap();
    assert_eq!(photos.summary.state, FolderState::Idle);
    assert_eq!(photos.progress(), None);

    assert!(steps[3].folder("music-0001").unwrap().paused);
    assert!(!steps[11].folder("music-0001").unwrap().paused);

    let phone = steps[4].device(PHONE).unwrap();
    assert_eq!(
        phone.connection.as_ref().unwrap().address,
        "198.51.100.3:22000"
    );
    assert!(!steps[5].device(LAPTOP).unwrap().connected());
    assert!(steps[6].device(LAPTOP).unwrap().paused);
    assert!(!steps[12].device(LAPTOP).unwrap().paused);
    // Events the client acts on leave the state alone.
    assert_eq!(steps[7], steps[6]);
    assert_eq!(steps[10], steps[9]);
}

#[test]
fn the_client_hears_what_to_ask_for_again() {
    let events = events();
    assert_eq!(
        events[7],
        Event::FolderCompletion {
            device: PHONE.to_owned()
        }
    );
    assert_eq!(events[8], Event::PendingChanged);
    assert_eq!(events[9], Event::ConfigSaved);
    assert_eq!(events[10], Event::Other);
}

#[test]
fn news_about_unknown_folders_and_devices_changes_nothing() {
    let state = state();
    let unknown = [
        Update::Event(Event::FolderPaused("nope".into())),
        Update::Event(Event::DeviceDisconnected("nope".into())),
        Update::Completion {
            device: "nope".into(),
            completion: 1.0,
            need_bytes: 1,
        },
        Update::FolderErrors {
            folder: "nope".into(),
            errors: Vec::new(),
        },
    ];
    for update in unknown {
        assert_eq!(state.apply(update), state);
    }
}

#[test]
fn completions_and_errors_arrive_on_their_own() {
    let state = state()
        .apply(Update::Completion {
            device: PHONE.into(),
            completion: 50.0,
            need_bytes: 10,
        })
        .apply(Update::FolderErrors {
            folder: "music-0001".into(),
            errors: Vec::new(),
        });
    assert_eq!(state.device(PHONE).unwrap().completion, Some(50.0));
    assert!(state.folder("music-0001").unwrap().errors.is_empty());
}

#[test]
fn a_clean_summary_clears_errors_syncthing_never_takes_back() {
    let state = state();
    let summary = state.folder("docs-abc12").unwrap().summary.clone();
    let failed = state.apply(Update::Event(Event::FolderErrors {
        folder: "docs-abc12".into(),
        errors: vec![FileError {
            path: "big.iso".into(),
            error: "disk full".into(),
        }],
    }));
    let still = failed.apply(Update::Event(Event::FolderSummary {
        folder: "docs-abc12".into(),
        summary: Summary {
            pull_errors: 1,
            ..summary.clone()
        },
    }));
    assert!(still.folder("docs-abc12").unwrap().has_errors());

    let clean = still.apply(Update::Event(Event::FolderSummary {
        folder: "docs-abc12".into(),
        summary,
    }));
    let docs = clean.folder("docs-abc12").unwrap();
    assert!(docs.errors.is_empty());
    assert!(!docs.has_errors());
}

#[test]
fn a_server_that_goes_away_keeps_its_folders_but_not_its_connections() {
    let state = state().apply(Update::Down(Error::Unreachable("refused".into())));
    assert_eq!(state.folders.len(), 4);
    assert!(state.devices.iter().all(|device| !device.connected()));
    assert_eq!(state.status(&[]), Status::Unreachable);
    assert_eq!(state.summary(&[]), "Syncthing does not answer: refused");

    let refused = state.apply(Update::Down(Error::Unauthorized));
    assert_eq!(refused.status(&[]), Status::Error);
    assert_eq!(ServerState::default().status(&[]), Status::Unreachable);
    assert_eq!(ServerState::default().summary(&[]), "Connecting…");
}

#[test]
fn pending_requests_can_be_replaced() {
    let state = state().apply(Update::Pending(Pending::default()));
    assert!(state.pending.is_empty());
}
