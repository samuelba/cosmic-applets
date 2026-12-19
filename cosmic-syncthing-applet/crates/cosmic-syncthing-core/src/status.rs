//! What a server, or all of them, amounts to: one status, a line about it, and its folders in
//! the order a user wants to see them.

use crate::format;
use crate::model::{Device, Folder};
use crate::state::{Link, ServerState};

/// From the least to the most worth telling: the panel shows the largest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Idle,
    Paused,
    /// No other device is connected.
    Disconnected,
    /// Syncthing does not answer, or not yet.
    Unreachable,
    Scanning,
    Syncing,
    Error,
}

/// The largest of several, or `None` for none.
pub fn overall(statuses: impl IntoIterator<Item = Status>) -> Option<Status> {
    statuses.into_iter().max()
}

/// What is left of what is syncing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub need_bytes: u64,
    pub global_bytes: u64,
}

impl Progress {
    /// From 0 to 100.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn percent(self) -> u8 {
        if self.global_bytes == 0 {
            return 100;
        }
        let done = self.global_bytes.saturating_sub(self.need_bytes);
        ((done as f64 / self.global_bytes as f64) * 100.0).floor() as u8
    }
}

impl std::ops::Add for Progress {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            need_bytes: self.need_bytes + other.need_bytes,
            global_bytes: self.global_bytes + other.global_bytes,
        }
    }
}

impl ServerState {
    pub fn visible_folders<'a>(&'a self, hidden: &'a [String]) -> impl Iterator<Item = &'a Folder> {
        self.folders
            .iter()
            .filter(move |folder| !hidden.contains(&folder.id))
    }

    pub fn status(&self, hidden: &[String]) -> Status {
        match &self.link {
            Link::Down(error) if error.needs_user() => return Status::Error,
            Link::Connecting | Link::Down(_) => return Status::Unreachable,
            Link::Online => {}
        }
        let folders: Vec<&Folder> = self.visible_folders(hidden).collect();
        let active = || folders.iter().filter(|folder| !folder.paused);
        if active().any(|folder| folder.has_errors()) {
            return Status::Error;
        }
        if active().any(|folder| folder.summary.state.is_syncing()) {
            return Status::Syncing;
        }
        if active().any(|folder| folder.summary.state.is_scanning()) {
            return Status::Scanning;
        }
        let all_folders_paused = !folders.is_empty() && active().next().is_none();
        let all_devices_paused =
            !self.devices.is_empty() && self.devices.iter().all(|device| device.paused);
        if all_folders_paused || all_devices_paused {
            return Status::Paused;
        }
        if !self.devices.is_empty() && !self.devices.iter().any(Device::connected) {
            return Status::Disconnected;
        }
        Status::Idle
    }

    /// What is left of the folders that sync now.
    pub fn progress(&self, hidden: &[String]) -> Option<Progress> {
        self.visible_folders(hidden)
            .filter(|folder| folder.is_syncing())
            .map(|folder| Progress {
                need_bytes: folder.summary.need_bytes,
                global_bytes: folder.summary.global_bytes,
            })
            .reduce(|a, b| a + b)
    }

    /// One line about the server, e.g. "Syncing 42 % · 1.2 GiB left".
    pub fn summary(&self, hidden: &[String]) -> String {
        match &self.link {
            Link::Connecting => return "Connecting…".to_owned(),
            Link::Down(error) => return error.to_string(),
            Link::Online => {}
        }
        match self.status(hidden) {
            Status::Error => {
                let count = self
                    .visible_folders(hidden)
                    .filter(|folder| !folder.paused && folder.has_errors())
                    .count();
                if count == 1 {
                    "A folder has errors".to_owned()
                } else {
                    format!("{count} folders have errors")
                }
            }
            Status::Syncing => match self.progress(hidden) {
                Some(progress) if progress.need_bytes > 0 => format!(
                    "Syncing {} % · {} left",
                    progress.percent(),
                    format::bytes(progress.need_bytes)
                ),
                _ => "Syncing".to_owned(),
            },
            Status::Scanning => "Scanning".to_owned(),
            Status::Paused => "Paused".to_owned(),
            Status::Disconnected => "No device is connected".to_owned(),
            Status::Unreachable => "Syncthing does not answer".to_owned(),
            Status::Idle => "Up to date".to_owned(),
        }
    }

    /// The folders to list: those that need attention first, then by name.
    pub fn listed_folders<'a>(
        &'a self,
        hidden: &'a [String],
        only_attention: bool,
    ) -> Vec<&'a Folder> {
        let mut folders: Vec<&Folder> = self
            .visible_folders(hidden)
            .filter(|folder| !only_attention || folder.needs_attention())
            .collect();
        folders.sort_by_cached_key(|folder| (rank(folder), folder.name().to_lowercase()));
        folders
    }

    /// Connected devices first, then by name.
    pub fn listed_devices(&self) -> Vec<&Device> {
        let mut devices: Vec<&Device> = self.devices.iter().collect();
        devices.sort_by_cached_key(|device| (!device.connected(), device.name().to_lowercase()));
        devices
    }
}

fn rank(folder: &Folder) -> u8 {
    if folder.paused {
        4
    } else if folder.has_errors() {
        0
    } else if folder.summary.state.is_syncing() {
        1
    } else if folder.needs_attention() {
        2
    } else {
        3
    }
}
