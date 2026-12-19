//! Syncthing's REST answers and events as they come, and what they mean for the model.

use std::collections::HashMap;

use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::Error;
use crate::model::{
    Change, ChangeAction, Connection, Connections, Device, FileError, Folder, FolderKind,
    FolderState, Pending, PendingDevice, PendingFolder, Summary, Traffic,
};
use crate::state::Snapshot;

pub fn parse<T: DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|error| Error::Protocol(format!("{what}: {error}")))
}

fn time(text: &str) -> Timestamp {
    text.parse().unwrap_or(Timestamp::UNIX_EPOCH)
}

/// `/rest/system/status`
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemStatus {
    #[serde(rename = "myID")]
    pub my_id: String,
    pub start_time: String,
}

/// `/rest/system/version`
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct SystemVersion {
    pub version: String,
}

/// `/rest/config`, the parts the applet uses.
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub folders: Vec<FolderConfig>,
    pub devices: Vec<DeviceConfig>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct FolderConfig {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub paused: bool,
    pub devices: Vec<FolderDevice>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct FolderDevice {
    #[serde(rename = "deviceID")]
    pub device_id: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct DeviceConfig {
    #[serde(rename = "deviceID")]
    pub device_id: String,
    pub name: String,
    pub paused: bool,
}

impl Config {
    /// The folders, with no numbers yet, and the devices other than `my_id`.
    pub fn into_model(self, my_id: &str) -> (Vec<Folder>, Vec<Device>) {
        let folders = self
            .folders
            .into_iter()
            .map(|folder| Folder {
                kind: FolderKind::parse(&folder.kind),
                devices: folder
                    .devices
                    .into_iter()
                    .map(|device| device.device_id)
                    .filter(|id| id != my_id)
                    .collect(),
                id: folder.id,
                label: folder.label,
                path: folder.path,
                paused: folder.paused,
                summary: Summary::default(),
                errors: Vec::new(),
            })
            .collect();
        let devices = self
            .devices
            .into_iter()
            .filter(|device| device.device_id != my_id)
            .map(|device| Device {
                id: device.device_id,
                name: device.name,
                paused: device.paused,
                ..Device::default()
            })
            .collect();
        (folders, devices)
    }
}

/// `/rest/db/status` and the summary in the `FolderSummary` event.
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct DbStatus {
    pub state: String,
    pub global_bytes: u64,
    pub need_bytes: u64,
    pub need_files: u64,
    pub need_directories: u64,
    pub need_symlinks: u64,
    pub need_deletes: u64,
    pub pull_errors: u64,
}

impl From<DbStatus> for Summary {
    fn from(status: DbStatus) -> Self {
        Self {
            state: FolderState::parse(&status.state),
            global_bytes: status.global_bytes,
            need_bytes: status.need_bytes,
            need_items: status.need_files
                + status.need_directories
                + status.need_symlinks
                + status.need_deletes,
            pull_errors: status.pull_errors,
        }
    }
}

/// `/rest/system/connections`
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct SystemConnections {
    pub connections: HashMap<String, ConnectionInfo>,
    pub total: TotalInfo,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConnectionInfo {
    pub connected: bool,
    pub address: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub is_local: bool,
    pub client_version: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TotalInfo {
    pub at: String,
    pub in_bytes_total: u64,
    pub out_bytes_total: u64,
}

impl From<SystemConnections> for Connections {
    fn from(answer: SystemConnections) -> Self {
        let mut devices: Vec<(String, Option<Connection>)> = answer
            .connections
            .into_iter()
            .map(|(id, info)| {
                let connection = info.connected.then_some(Connection {
                    address: info.address,
                    kind: info.kind,
                    local: info.is_local,
                    client_version: info.client_version,
                });
                (id, connection)
            })
            .collect();
        devices.sort_by(|a, b| a.0.cmp(&b.0));
        Self {
            total: Traffic {
                at: time(&answer.total.at),
                received: answer.total.in_bytes_total,
                sent: answer.total.out_bytes_total,
            },
            devices,
        }
    }
}

/// `/rest/db/completion`
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Completion {
    pub completion: f64,
    pub need_bytes: u64,
}

/// `/rest/folder/errors`
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct FolderErrors {
    pub errors: Option<Vec<FileErrorInfo>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct FileErrorInfo {
    pub path: String,
    pub error: String,
}

fn file_errors(errors: Option<Vec<FileErrorInfo>>) -> Vec<FileError> {
    errors
        .unwrap_or_default()
        .into_iter()
        .map(|info| FileError {
            path: info.path,
            error: info.error,
        })
        .collect()
}

impl From<FolderErrors> for Vec<FileError> {
    fn from(answer: FolderErrors) -> Self {
        file_errors(answer.errors)
    }
}

/// `/rest/cluster/pending/devices`
pub type PendingDevices = HashMap<String, PendingDeviceInfo>;

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct PendingDeviceInfo {
    pub name: String,
    pub address: String,
}

/// `/rest/cluster/pending/folders`
pub type PendingFolders = HashMap<String, PendingFolderInfo>;

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PendingFolderInfo {
    pub offered_by: HashMap<String, Offer>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Offer {
    pub label: String,
}

pub fn pending(devices: PendingDevices, folders: PendingFolders) -> Pending {
    let mut devices: Vec<PendingDevice> = devices
        .into_iter()
        .map(|(id, info)| PendingDevice {
            id,
            name: info.name,
            address: info.address,
        })
        .collect();
    devices.sort_by(|a, b| a.id.cmp(&b.id));
    let mut folders: Vec<PendingFolder> = folders
        .into_iter()
        .map(|(id, info)| {
            let mut offered_by: Vec<(String, Offer)> = info.offered_by.into_iter().collect();
            offered_by.sort_by(|a, b| a.0.cmp(&b.0));
            let label = offered_by
                .iter()
                .map(|(_, offer)| offer.label.clone())
                .find(|label| !label.is_empty())
                .unwrap_or_default();
            PendingFolder {
                id,
                label,
                offered_by: offered_by.into_iter().map(|(device, _)| device).collect(),
            }
        })
        .collect();
    folders.sort_by(|a, b| a.id.cmp(&b.id));
    Pending { devices, folders }
}

/// One entry of `/rest/events` or `/rest/events/disk`.
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct RawEvent {
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    pub time: String,
    pub data: serde_json::Value,
}

/// What an event says, for the events the applet asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    StateChanged {
        folder: String,
        state: FolderState,
    },
    FolderSummary {
        folder: String,
        summary: Summary,
    },
    FolderErrors {
        folder: String,
        errors: Vec<FileError>,
    },
    FolderPaused(String),
    FolderResumed(String),
    DeviceConnected {
        device: String,
        connection: Connection,
    },
    DeviceDisconnected(String),
    DevicePaused(String),
    DeviceResumed(String),
    /// How far a device is with a folder. The client asks again for the device as a whole.
    FolderCompletion {
        device: String,
    },
    /// The pending devices or folders changed. The client asks for them again.
    PendingChanged,
    /// The configuration changed. The client takes a new snapshot.
    ConfigSaved,
    Other,
}

/// The event types the applet follows on `/rest/events`.
pub const EVENTS: &[&str] = &[
    "StateChanged",
    "FolderSummary",
    "FolderErrors",
    "FolderPaused",
    "FolderResumed",
    "FolderCompletion",
    "DeviceConnected",
    "DeviceDisconnected",
    "DevicePaused",
    "DeviceResumed",
    "PendingDevicesChanged",
    "PendingFoldersChanged",
    "ConfigSaved",
];

#[derive(Deserialize, Default)]
#[serde(default)]
struct StateChangedData {
    folder: String,
    to: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FolderSummaryData {
    folder: String,
    summary: DbStatus,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FolderErrorsData {
    folder: String,
    errors: Option<Vec<FileErrorInfo>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FolderData {
    id: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeviceConnectedData {
    id: String,
    addr: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "clientVersion")]
    client_version: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeviceIdData {
    id: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeviceData {
    device: String,
}

fn data<T: DeserializeOwned + Default>(value: serde_json::Value) -> T {
    serde_json::from_value(value).unwrap_or_default()
}

impl From<RawEvent> for Event {
    fn from(event: RawEvent) -> Self {
        match event.kind.as_str() {
            "StateChanged" => {
                let data: StateChangedData = data(event.data);
                Self::StateChanged {
                    folder: data.folder,
                    state: FolderState::parse(&data.to),
                }
            }
            "FolderSummary" => {
                let data: FolderSummaryData = data(event.data);
                Self::FolderSummary {
                    folder: data.folder,
                    summary: data.summary.into(),
                }
            }
            "FolderErrors" => {
                let data: FolderErrorsData = data(event.data);
                Self::FolderErrors {
                    folder: data.folder,
                    errors: file_errors(data.errors),
                }
            }
            "FolderPaused" => Self::FolderPaused(data::<FolderData>(event.data).id),
            "FolderResumed" => Self::FolderResumed(data::<FolderData>(event.data).id),
            "DeviceConnected" => {
                let data: DeviceConnectedData = data(event.data);
                Self::DeviceConnected {
                    device: data.id,
                    connection: Connection {
                        // Syncthing does not say here whether the address is local.
                        local: false,
                        address: data.addr,
                        kind: data.kind,
                        client_version: data.client_version,
                    },
                }
            }
            "DeviceDisconnected" => Self::DeviceDisconnected(data::<DeviceIdData>(event.data).id),
            "DevicePaused" => Self::DevicePaused(data::<DeviceData>(event.data).device),
            "DeviceResumed" => Self::DeviceResumed(data::<DeviceData>(event.data).device),
            "FolderCompletion" => Self::FolderCompletion {
                device: data::<DeviceData>(event.data).device,
            },
            "PendingDevicesChanged" | "PendingFoldersChanged" => Self::PendingChanged,
            "ConfigSaved" => Self::ConfigSaved,
            _ => Self::Other,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct DiskData {
    action: String,
    folder: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
    modified_by: String,
}

impl RawEvent {
    /// A `LocalChangeDetected` or `RemoteChangeDetected` event from `/rest/events/disk`.
    pub fn into_change(self) -> Option<Change> {
        let local = match self.kind.as_str() {
            "LocalChangeDetected" => true,
            "RemoteChangeDetected" => false,
            _ => return None,
        };
        let data: DiskData = data(self.data);
        Some(Change {
            id: self.id,
            time: time(&self.time),
            folder: data.folder,
            path: data.path,
            action: ChangeAction::parse(&data.action),
            directory: data.kind == "dir",
            local,
            by: data.modified_by,
        })
    }
}

/// Every answer a snapshot is made of.
#[derive(Debug, Default)]
pub struct Parts {
    pub status: SystemStatus,
    pub version: SystemVersion,
    pub config: Config,
    /// `/rest/db/status`, by folder ID.
    pub summaries: HashMap<String, DbStatus>,
    /// `/rest/folder/errors`, by folder ID.
    pub errors: HashMap<String, FolderErrors>,
    pub connections: Option<SystemConnections>,
    /// `/rest/db/completion?device=`, by device ID.
    pub completions: HashMap<String, Completion>,
    pub pending_devices: PendingDevices,
    pub pending_folders: PendingFolders,
    /// `/rest/events/disk`
    pub disk: Vec<RawEvent>,
}

impl Parts {
    pub fn into_snapshot(mut self) -> Snapshot {
        let my_id = self.status.my_id;
        let (mut folders, mut devices) = self.config.into_model(&my_id);
        for folder in &mut folders {
            if let Some(summary) = self.summaries.remove(&folder.id) {
                folder.summary = summary.into();
            }
            if let Some(errors) = self.errors.remove(&folder.id) {
                folder.errors = errors.into();
            }
        }
        for device in &mut devices {
            if let Some(completion) = self.completions.remove(&device.id) {
                device.completion = Some(completion.completion);
                device.need_bytes = completion.need_bytes;
            }
        }
        Snapshot {
            my_id,
            version: self.version.version,
            folders,
            devices,
            pending: pending(self.pending_devices, self.pending_folders),
            recent: self
                .disk
                .into_iter()
                .filter_map(RawEvent::into_change)
                .collect(),
            connections: self.connections.map(Connections::from),
        }
    }
}
