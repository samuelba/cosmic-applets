//! What a Syncthing server is made of, as the applet sees it.

use jiff::Timestamp;

/// How many characters of a device ID Syncthing shows as its short form.
const SHORT_ID: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolderKind {
    #[default]
    SendReceive,
    SendOnly,
    ReceiveOnly,
    ReceiveEncrypted,
}

impl FolderKind {
    pub fn parse(kind: &str) -> Self {
        match kind {
            "sendonly" => Self::SendOnly,
            "receiveonly" => Self::ReceiveOnly,
            "receiveencrypted" => Self::ReceiveEncrypted,
            _ => Self::SendReceive,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FolderState {
    #[default]
    Unknown,
    Idle,
    Scanning,
    ScanWaiting,
    Syncing,
    SyncWaiting,
    SyncPreparing,
    Cleaning,
    CleanWaiting,
    Error,
    Other(String),
}

impl FolderState {
    pub fn parse(state: &str) -> Self {
        match state {
            "" | "unknown" => Self::Unknown,
            "idle" => Self::Idle,
            "scanning" => Self::Scanning,
            "scan-waiting" => Self::ScanWaiting,
            "syncing" => Self::Syncing,
            "sync-waiting" => Self::SyncWaiting,
            "sync-preparing" => Self::SyncPreparing,
            "cleaning" => Self::Cleaning,
            "clean-waiting" => Self::CleanWaiting,
            "error" => Self::Error,
            other => Self::Other(other.to_owned()),
        }
    }

    pub fn is_syncing(&self) -> bool {
        matches!(
            self,
            Self::Syncing | Self::SyncWaiting | Self::SyncPreparing
        )
    }

    pub fn is_scanning(&self) -> bool {
        matches!(self, Self::Scanning | Self::ScanWaiting)
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Unknown => "Unknown",
            Self::Idle => "Up to date",
            Self::Scanning => "Scanning",
            Self::ScanWaiting => "Waiting to scan",
            Self::Syncing => "Syncing",
            Self::SyncWaiting => "Waiting to sync",
            Self::SyncPreparing => "Preparing to sync",
            Self::Cleaning => "Cleaning versions",
            Self::CleanWaiting => "Waiting to clean",
            Self::Error => "Stopped",
            Self::Other(other) => other,
        }
    }
}

/// A folder's numbers, as `/rest/db/status` and the `FolderSummary` event give them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    pub state: FolderState,
    pub global_bytes: u64,
    pub need_bytes: u64,
    /// Files, directories, links and deletions still to do.
    pub need_items: u64,
    pub pull_errors: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileError {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Folder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub kind: FolderKind,
    pub paused: bool,
    /// The other devices it is shared with.
    pub devices: Vec<String>,
    pub summary: Summary,
    pub errors: Vec<FileError>,
}

impl Folder {
    pub fn name(&self) -> &str {
        if self.label.is_empty() {
            &self.id
        } else {
            &self.label
        }
    }

    pub fn has_errors(&self) -> bool {
        self.summary.state == FolderState::Error
            || self.summary.pull_errors > 0
            || !self.errors.is_empty()
    }

    pub fn is_syncing(&self) -> bool {
        !self.paused && self.summary.state.is_syncing()
    }

    /// How much is there, from 0 to 1, while it syncs.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn progress(&self) -> Option<f32> {
        let summary = &self.summary;
        (self.is_syncing() && summary.global_bytes > 0).then(|| {
            let done = summary.global_bytes.saturating_sub(summary.need_bytes);
            (done as f64 / summary.global_bytes as f64) as f32
        })
    }

    /// Errors, syncing or scanning: what a user wants to see first.
    pub fn needs_attention(&self) -> bool {
        !self.paused
            && (self.has_errors()
                || self.summary.state.is_syncing()
                || self.summary.state.is_scanning()
                || self.summary.need_items > 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub address: String,
    /// Syncthing's own word for it, e.g. `tcp-client`, `quic-server` or `relay-client`.
    pub kind: String,
    /// On the local network, as Syncthing judges it.
    pub local: bool,
    pub client_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Lan,
    Direct,
    Relay,
}

impl Connection {
    pub fn route(&self) -> Route {
        if self.kind.starts_with("relay") {
            Route::Relay
        } else if self.local {
            Route::Lan
        } else {
            Route::Direct
        }
    }
}

impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lan => "LAN",
            Self::Direct => "Direct",
            Self::Relay => "Relay",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paused: bool,
    pub connection: Option<Connection>,
    /// How much of what it shares with this server it has, from 0 to 100.
    pub completion: Option<f64>,
    pub need_bytes: u64,
}

impl Device {
    pub fn short_id(&self) -> &str {
        short_id(&self.id)
    }

    pub fn name(&self) -> &str {
        if self.name.is_empty() {
            self.short_id()
        } else {
            &self.name
        }
    }

    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }
}

pub fn short_id(id: &str) -> &str {
    id.get(..SHORT_ID).unwrap_or(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeAction {
    Added,
    Modified,
    Deleted,
}

impl ChangeAction {
    pub fn parse(action: &str) -> Self {
        match action {
            "added" => Self::Added,
            "deleted" => Self::Deleted,
            _ => Self::Modified,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Modified => "Changed",
            Self::Deleted => "Deleted",
        }
    }
}

/// A file or directory that changed, here or on another device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The disk event's ID, to know which ones were seen.
    pub id: u64,
    pub time: Timestamp,
    pub folder: String,
    pub path: String,
    pub action: ChangeAction,
    pub directory: bool,
    /// Changed on this server's device rather than on another.
    pub local: bool,
    /// The short ID of the device that changed it.
    pub by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDevice {
    pub id: String,
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFolder {
    pub id: String,
    pub label: String,
    /// The devices that offer it.
    pub offered_by: Vec<String>,
}

/// Devices that want to connect and folders that others want to share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pending {
    pub devices: Vec<PendingDevice>,
    pub folders: Vec<PendingFolder>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && self.folders.is_empty()
    }
}

/// Bytes moved since Syncthing started, at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Traffic {
    pub at: Timestamp,
    pub received: u64,
    pub sent: u64,
}

/// Bytes per second.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rates {
    pub down: f64,
    pub up: f64,
}

impl Rates {
    /// From two readings; nothing when the clock or the counters went backwards.
    #[allow(clippy::cast_precision_loss)]
    pub fn between(before: &Traffic, after: &Traffic) -> Option<Self> {
        let seconds = after.at.duration_since(before.at).as_secs_f64();
        if seconds <= 0.0 || after.received < before.received || after.sent < before.sent {
            return None;
        }
        Some(Self {
            down: (after.received - before.received) as f64 / seconds,
            up: (after.sent - before.sent) as f64 / seconds,
        })
    }
}

/// Who is connected and how much moved, from `/rest/system/connections`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connections {
    pub total: Traffic,
    /// By device ID: its connection, or `None` when it is not connected.
    pub devices: Vec<(String, Option<Connection>)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_folder_state_reads_back_with_a_label() {
        let states = [
            ("", FolderState::Unknown),
            ("idle", FolderState::Idle),
            ("scanning", FolderState::Scanning),
            ("scan-waiting", FolderState::ScanWaiting),
            ("syncing", FolderState::Syncing),
            ("sync-waiting", FolderState::SyncWaiting),
            ("sync-preparing", FolderState::SyncPreparing),
            ("cleaning", FolderState::Cleaning),
            ("clean-waiting", FolderState::CleanWaiting),
            ("error", FolderState::Error),
            ("new-state", FolderState::Other("new-state".into())),
        ];
        for (text, state) in states {
            assert_eq!(FolderState::parse(text), state);
            assert!(!state.label().is_empty());
        }
        assert_eq!(FolderState::parse("new-state").label(), "new-state");
        assert!(FolderState::SyncWaiting.is_syncing() && !FolderState::Idle.is_syncing());
    }

    #[test]
    fn kinds_actions_and_routes_have_names() {
        assert_eq!(FolderKind::parse("sendonly"), FolderKind::SendOnly);
        assert_eq!(
            FolderKind::parse("receiveencrypted"),
            FolderKind::ReceiveEncrypted
        );
        assert_eq!(FolderKind::parse("anything"), FolderKind::SendReceive);
        assert_eq!(ChangeAction::parse("added").label(), "Added");
        assert_eq!(ChangeAction::parse("modified").label(), "Changed");
        assert_eq!(ChangeAction::parse("deleted").label(), "Deleted");
        let routes = [Route::Lan, Route::Direct, Route::Relay].map(Route::label);
        assert_eq!(routes, ["LAN", "Direct", "Relay"]);
        assert_eq!(short_id("ABC"), "ABC");
    }

    #[test]
    fn a_folder_without_a_label_goes_by_its_id_and_paused_ones_need_nothing() {
        let folder = Folder {
            id: "x1".into(),
            summary: Summary {
                state: FolderState::Syncing,
                ..Summary::default()
            },
            ..Folder::default()
        };
        assert_eq!(folder.name(), "x1");
        assert!(folder.needs_attention());
        assert_eq!(folder.progress(), None);
        let paused = Folder {
            paused: true,
            ..folder
        };
        assert!(!paused.needs_attention() && !paused.is_syncing());
        assert!(Pending::default().is_empty());
    }
}
