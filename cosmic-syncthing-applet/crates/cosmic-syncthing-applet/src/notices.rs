//! What deserves a notification when a server's state changes: each is told once, on the change.

use cosmic_syncthing_core::{Device, Folder, ServerState};

use crate::config::{Config, ServerConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub summary: String,
    pub body: String,
}

/// The notices for going from `before` to `after` on `server`. Nothing is told while the
/// applet learns a server for the first time, nor about folders the user hid.
pub fn notices(
    before: &ServerState,
    after: &ServerState,
    server: &ServerConfig,
    config: &Config,
) -> Vec<Notice> {
    if !before.is_online() || !after.is_online() {
        return Vec::new();
    }
    let mut notices = Vec::new();
    let watched = |folder: &&Folder| !folder.paused && !server.is_hidden(&folder.id);
    let earlier = |folder: &Folder| before.folder(&folder.id);
    for folder in after.folders.iter().filter(watched) {
        let was = earlier(folder);
        if config.notify_errors && folder.has_errors() && !was.is_some_and(Folder::has_errors) {
            notices.push(Notice {
                summary: format!("{} has errors", folder.name()),
                body: folder_error(folder, &server.name),
            });
        }
        let finished = was.is_some_and(Folder::is_syncing)
            && !folder.is_syncing()
            && folder.summary.need_items == 0
            && !folder.has_errors();
        if config.notify_finished && finished {
            notices.push(Notice {
                summary: format!("{} is up to date", folder.name()),
                body: format!("Syncing finished on {}.", server.name),
            });
        }
    }
    if config.notify_pending {
        for device in &after.pending.devices {
            if !before.pending.devices.iter().any(|old| old.id == device.id) {
                let name = if device.name.is_empty() {
                    cosmic_syncthing_core::model::short_id(&device.id)
                } else {
                    &device.name
                };
                notices.push(Notice {
                    summary: format!("{name} wants to connect"),
                    body: format!("Accept it in the web UI of {}.", server.name),
                });
            }
        }
        for folder in &after.pending.folders {
            if !before.pending.folders.iter().any(|old| old.id == folder.id) {
                let label = if folder.label.is_empty() {
                    &folder.id
                } else {
                    &folder.label
                };
                let by = folder
                    .offered_by
                    .first()
                    .and_then(|id| after.device(id))
                    .map_or("Another device", Device::name);
                notices.push(Notice {
                    summary: format!("{by} shares {label}"),
                    body: format!("Accept it in the web UI of {}.", server.name),
                });
            }
        }
    }
    if config.notify_offline {
        for device in &after.devices {
            let was_connected = before.device(&device.id).is_some_and(Device::connected);
            if was_connected && !device.connected() && !device.paused {
                notices.push(Notice {
                    summary: format!("{} went offline", device.name()),
                    body: format!("It no longer syncs with {}.", server.name),
                });
            }
        }
    }
    notices
}

fn folder_error(folder: &Folder, server: &str) -> String {
    match folder.errors.as_slice() {
        [] => format!("Syncthing stopped syncing it on {server}."),
        [only] => format!("{}: {}", only.path, only.error),
        [first, rest @ ..] => format!("{}: {} (and {} more)", first.path, first.error, rest.len()),
    }
}

#[cfg(test)]
mod tests {
    use cosmic_syncthing_core::{
        Connection, FileError, FolderState, Link, Pending, PendingDevice, PendingFolder, Summary,
    };

    use super::*;

    fn folder(id: &str, state: FolderState) -> Folder {
        Folder {
            id: id.to_owned(),
            label: id.to_uppercase(),
            summary: Summary {
                state,
                ..Summary::default()
            },
            ..Folder::default()
        }
    }

    fn device(id: &str, connected: bool) -> Device {
        Device {
            id: id.to_owned(),
            name: id.to_owned(),
            connection: connected.then(|| Connection {
                address: String::new(),
                kind: "tcp-client".into(),
                local: true,
                client_version: String::new(),
            }),
            ..Device::default()
        }
    }

    fn online(folders: Vec<Folder>, devices: Vec<Device>) -> ServerState {
        ServerState {
            link: Link::Online,
            folders,
            devices,
            ..ServerState::default()
        }
    }

    fn server() -> ServerConfig {
        ServerConfig {
            name: "NAS".into(),
            ..ServerConfig::default()
        }
    }

    fn everything() -> Config {
        Config {
            notify_finished: true,
            notify_offline: true,
            ..Config::default()
        }
    }

    fn summaries(notices: &[Notice]) -> Vec<&str> {
        notices
            .iter()
            .map(|notice| notice.summary.as_str())
            .collect()
    }

    #[test]
    fn new_errors_are_told_once() {
        let before = online(vec![folder("a", FolderState::Idle)], vec![]);
        let mut broken = folder("a", FolderState::Idle);
        broken.errors = vec![
            FileError {
                path: "x".into(),
                error: "denied".into(),
            },
            FileError {
                path: "y".into(),
                error: "denied".into(),
            },
        ];
        let after = online(vec![broken], vec![]);
        let told = notices(&before, &after, &server(), &Config::default());
        assert_eq!(summaries(&told), ["A has errors"]);
        assert_eq!(told[0].body, "x: denied (and 1 more)");
        assert!(notices(&after, &after, &server(), &Config::default()).is_empty());
    }

    #[test]
    fn hidden_and_paused_folders_stay_quiet() {
        let before = online(vec![folder("a", FolderState::Idle)], vec![]);
        let after = online(vec![folder("a", FolderState::Error)], vec![]);
        let hiding = ServerConfig {
            hidden_folders: vec!["a".into()],
            ..server()
        };
        assert!(notices(&before, &after, &hiding, &Config::default()).is_empty());
        let mut paused = folder("a", FolderState::Error);
        paused.paused = true;
        let after = online(vec![paused], vec![]);
        assert!(notices(&before, &after, &server(), &Config::default()).is_empty());
    }

    #[test]
    fn finishing_and_going_offline_are_told_when_asked_for() {
        let before = online(
            vec![folder("a", FolderState::Syncing)],
            vec![device("laptop", true)],
        );
        let after = online(
            vec![folder("a", FolderState::Idle)],
            vec![device("laptop", false)],
        );
        let told = notices(&before, &after, &server(), &everything());
        assert_eq!(summaries(&told), ["A is up to date", "laptop went offline"]);
        assert!(notices(&before, &after, &server(), &Config::default()).is_empty());
    }

    #[test]
    fn new_requests_are_told() {
        let before = online(vec![], vec![device("laptop", true)]);
        let after = ServerState {
            pending: Pending {
                devices: vec![PendingDevice {
                    id: "DDDDDDD-X".into(),
                    name: String::new(),
                    address: String::new(),
                }],
                folders: vec![PendingFolder {
                    id: "shared".into(),
                    label: "Shared".into(),
                    offered_by: vec!["laptop".into()],
                }],
            },
            ..before.clone()
        };
        let told = notices(&before, &after, &server(), &Config::default());
        assert_eq!(
            summaries(&told),
            ["DDDDDDD wants to connect", "laptop shares Shared"]
        );
        assert!(notices(&after, &after, &server(), &Config::default()).is_empty());
    }

    #[test]
    fn nothing_is_told_while_a_server_is_learned_or_lost() {
        let after = online(vec![folder("a", FolderState::Error)], vec![]);
        assert!(notices(&ServerState::default(), &after, &server(), &everything()).is_empty());
        let down = ServerState {
            link: Link::Down(cosmic_syncthing_core::Error::Unauthorized),
            ..after.clone()
        };
        assert!(notices(&after, &down, &server(), &everything()).is_empty());
    }
}
