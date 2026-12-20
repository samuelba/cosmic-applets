//! A server's state, and how each piece of news changes it.

use crate::Error;
use crate::model::{Change, Connections, Device, FileError, Folder, Pending, Rates, Traffic};
use crate::wire::Event;

/// How many recent changes are kept.
pub const RECENT: usize = 50;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Link {
    #[default]
    Connecting,
    Online,
    Down(Error),
}

/// Everything the client reads when it (re)connects.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub my_id: String,
    pub version: String,
    pub folders: Vec<Folder>,
    pub devices: Vec<Device>,
    pub pending: Pending,
    /// Newest first.
    pub recent: Vec<Change>,
    pub connections: Option<Connections>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Snapshot(Box<Snapshot>),
    Event(Event),
    /// New disk events, in any order.
    Changes(Vec<Change>),
    Connections(Connections),
    Completion {
        device: String,
        completion: f64,
        need_bytes: u64,
    },
    FolderErrors {
        folder: String,
        errors: Vec<FileError>,
    },
    Pending(Pending),
    Down(Error),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServerState {
    pub link: Link,
    pub my_id: String,
    pub version: String,
    pub folders: Vec<Folder>,
    pub devices: Vec<Device>,
    pub pending: Pending,
    /// Newest first, at most [`RECENT`].
    pub recent: Vec<Change>,
    pub traffic: Option<Traffic>,
    pub rates: Rates,
}

impl ServerState {
    /// The state after `update`.
    #[must_use]
    pub fn apply(&self, update: Update) -> Self {
        let mut next = self.clone();
        match update {
            Update::Snapshot(snapshot) => next = Self::from_snapshot(*snapshot),
            Update::Event(event) => next.event(event),
            Update::Changes(changes) => next.recent = merged(&self.recent, changes),
            Update::Connections(connections) => next.connections(&connections),
            Update::Completion {
                device,
                completion,
                need_bytes,
            } => {
                if let Some(device) = next.device_mut(&device) {
                    device.completion = Some(completion);
                    device.need_bytes = need_bytes;
                }
            }
            Update::FolderErrors { folder, errors } => {
                if let Some(folder) = next.folder_mut(&folder) {
                    folder.errors = errors;
                }
            }
            Update::Pending(pending) => next.pending = pending,
            Update::Down(error) => {
                next.link = Link::Down(error);
                next.traffic = None;
                next.rates = Rates::default();
                for device in &mut next.devices {
                    device.connection = None;
                }
            }
        }
        next
    }

    pub fn is_online(&self) -> bool {
        self.link == Link::Online
    }

    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// The device a change's short ID names, this server's own included.
    pub fn device_name(&self, short_id: &str) -> Option<&str> {
        if !short_id.is_empty() && self.my_id.starts_with(short_id) {
            return Some("This device");
        }
        self.devices
            .iter()
            .find(|device| !short_id.is_empty() && device.id.starts_with(short_id))
            .map(Device::name)
    }

    fn from_snapshot(snapshot: Snapshot) -> Self {
        let mut state = Self {
            link: Link::Online,
            my_id: snapshot.my_id,
            version: snapshot.version,
            folders: snapshot.folders,
            devices: snapshot.devices,
            pending: snapshot.pending,
            recent: merged(&[], snapshot.recent),
            traffic: None,
            rates: Rates::default(),
        };
        if let Some(connections) = snapshot.connections {
            state.connections(&connections);
        }
        state
    }

    fn folder_mut(&mut self, id: &str) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|folder| folder.id == id)
    }

    fn device_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| device.id == id)
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::StateChanged { folder, state } => {
                if let Some(folder) = self.folder_mut(&folder) {
                    folder.summary.state = state;
                }
            }
            Event::FolderSummary { folder, summary } => {
                if let Some(folder) = self.folder_mut(&folder) {
                    // Syncthing tells of new pull errors, but not that they are gone.
                    if summary.pull_errors == 0 {
                        folder.errors.clear();
                    }
                    folder.summary = summary;
                }
            }
            Event::FolderErrors { folder, errors } => {
                if let Some(folder) = self.folder_mut(&folder) {
                    folder.errors = errors;
                }
            }
            Event::FolderPaused(id) => self.pause_folder(&id, true),
            Event::FolderResumed(id) => self.pause_folder(&id, false),
            Event::DeviceConnected { device, connection } => {
                if let Some(device) = self.device_mut(&device) {
                    device.connection = Some(connection);
                }
            }
            Event::DeviceDisconnected(device) => {
                if let Some(device) = self.device_mut(&device) {
                    device.connection = None;
                }
            }
            Event::DevicePaused(id) => self.pause_device(&id, true),
            Event::DeviceResumed(id) => self.pause_device(&id, false),
            Event::FolderCompletion { .. }
            | Event::PendingChanged
            | Event::ConfigSaved
            | Event::Other => {}
        }
    }

    fn pause_folder(&mut self, id: &str, paused: bool) {
        if let Some(folder) = self.folder_mut(id) {
            folder.paused = paused;
        }
    }

    fn pause_device(&mut self, id: &str, paused: bool) {
        if let Some(device) = self.device_mut(id) {
            device.paused = paused;
        }
    }

    fn connections(&mut self, connections: &Connections) {
        for device in &mut self.devices {
            device.connection = connections
                .devices
                .iter()
                .find(|(id, _)| *id == device.id)
                .and_then(|(_, connection)| connection.clone());
        }
        self.rates = self
            .traffic
            .and_then(|before| Rates::between(&before, &connections.total))
            .unwrap_or_default();
        self.traffic = Some(connections.total);
    }
}

/// `old` and `new` together, newest first, each once, at most [`RECENT`].
fn merged(old: &[Change], new: Vec<Change>) -> Vec<Change> {
    let mut all: Vec<Change> = new;
    all.extend(old.iter().cloned());
    all.sort_by_key(|change| std::cmp::Reverse(change.id));
    all.dedup_by_key(|change| change.id);
    all.truncate(RECENT);
    all
}
