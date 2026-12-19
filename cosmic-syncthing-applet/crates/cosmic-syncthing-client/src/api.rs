//! Syncthing's REST API: what the applet reads and what it changes.

use std::collections::HashMap;
use std::time::Duration;

use cosmic_syncthing_core::wire::{self, Event, Parts, RawEvent};
use cosmic_syncthing_core::{Change, Connections, Error, FileError, Pending, Snapshot};
use futures::{StreamExt as _, TryStreamExt as _};
use hyper::Method;
use serde::de::DeserializeOwned;

use crate::http::{Endpoint, Http, escape};

const PATIENCE: Duration = Duration::from_secs(15);
/// How long Syncthing holds a request for events before it answers with none.
const EVENT_WAIT: Duration = Duration::from_secs(60);
/// How many recent changes the snapshot asks for.
const DISK_EVENTS: usize = 25;
/// How many requests a snapshot sends at once.
const AT_ONCE: usize = 6;

/// One Syncthing instance, by its GUI address and API key.
#[derive(Debug, Clone)]
pub struct Server {
    http: Http,
}

impl Server {
    pub fn new(endpoint: Endpoint, key: &str, pin: Option<&str>) -> Self {
        Self {
            http: Http::new(endpoint, key, pin),
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        self.http.endpoint()
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let body = self.http.send(Method::GET, path, None, PATIENCE).await?;
        wire::parse(path, &body)
    }

    async fn post(&self, path: &str) -> Result<(), Error> {
        self.http.send(Method::POST, path, None, PATIENCE).await?;
        Ok(())
    }

    async fn patch(&self, path: &str, json: &serde_json::Value) -> Result<(), Error> {
        let body = serde_json::to_vec(json).map_err(|e| Error::Protocol(e.to_string()))?;
        self.http
            .send(Method::PATCH, path, Some(body), PATIENCE)
            .await?;
        Ok(())
    }

    /// Whether the address and key work: the server's device ID.
    pub async fn check(&self) -> Result<String, Error> {
        let status: wire::SystemStatus = self.get("/rest/system/status").await?;
        Ok(status.my_id)
    }

    pub async fn snapshot(&self) -> Result<Snapshot, Error> {
        let status: wire::SystemStatus = self.get("/rest/system/status").await?;
        let version = self.get("/rest/system/version").await?;
        let config: wire::Config = self.get("/rest/config").await?;
        // Syncthing has neither a status nor errors for a paused folder.
        let folders: Vec<String> = config
            .folders
            .iter()
            .filter(|f| !f.paused)
            .map(|f| f.id.clone())
            .collect();
        let devices: Vec<String> = config
            .devices
            .iter()
            .map(|d| d.device_id.clone())
            .filter(|id| *id != status.my_id)
            .collect();
        let summaries = self
            .each(&folders, |id| {
                format!("/rest/db/status?folder={}", escape(id))
            })
            .await?;
        let errors = self
            .each(&folders, |id| {
                format!("/rest/folder/errors?folder={}", escape(id))
            })
            .await?;
        let completions = self
            .each(&devices, |id| {
                format!("/rest/db/completion?device={}", escape(id))
            })
            .await?;
        let parts = Parts {
            status,
            version,
            config,
            summaries,
            errors,
            connections: Some(self.get("/rest/system/connections").await?),
            completions,
            pending_devices: self.get("/rest/cluster/pending/devices").await?,
            pending_folders: self.get("/rest/cluster/pending/folders").await?,
            disk: self
                .get(&format!("/rest/events/disk?limit={DISK_EVENTS}&timeout=0"))
                .await?,
        };
        Ok(parts.into_snapshot())
    }

    /// The same request for each ID, a few at once, by ID. An ID that Syncthing does not know
    /// (any more), such as a folder paused since its config was read, is left out.
    async fn each<T: DeserializeOwned>(
        &self,
        ids: &[String],
        path: impl Fn(&str) -> String,
    ) -> Result<HashMap<String, T>, Error> {
        let requests: Vec<(String, String)> = ids.iter().map(|id| (id.clone(), path(id))).collect();
        let answers: Vec<Option<(String, T)>> = futures::stream::iter(requests)
            .map(|(id, path)| {
                let server = self.clone();
                async move {
                    match server.get::<T>(&path).await {
                        Ok(answer) => Ok(Some((id, answer))),
                        Err(Error::Status { status: 404, .. }) => Ok(None),
                        Err(error) => Err(error),
                    }
                }
            })
            .buffer_unordered(AT_ONCE)
            .try_collect()
            .await?;
        Ok(answers.into_iter().flatten().collect())
    }

    pub async fn connections(&self) -> Result<Connections, Error> {
        let answer: wire::SystemConnections = self.get("/rest/system/connections").await?;
        Ok(answer.into())
    }

    pub async fn completion(&self, device: &str) -> Result<wire::Completion, Error> {
        self.get(&format!("/rest/db/completion?device={}", escape(device)))
            .await
    }

    pub async fn folder_errors(&self, folder: &str) -> Result<Vec<FileError>, Error> {
        let answer: wire::FolderErrors = self
            .get(&format!("/rest/folder/errors?folder={}", escape(folder)))
            .await?;
        Ok(answer.into())
    }

    pub async fn pending(&self) -> Result<Pending, Error> {
        let devices = self.get("/rest/cluster/pending/devices").await?;
        let folders = self.get("/rest/cluster/pending/folders").await?;
        Ok(wire::pending(devices, folders))
    }

    /// The ID of the newest event the applet follows, to wait for those after it.
    pub async fn last_event_id(&self) -> Result<u64, Error> {
        let path = format!("{}&limit=1&timeout=0", events_path());
        let events: Vec<RawEvent> = self.get(&path).await?;
        Ok(events.last().map_or(0, |event| event.id))
    }

    /// The events after `since`, waiting up to a minute for one.
    pub async fn events(&self, since: u64) -> Result<Vec<(u64, Event)>, Error> {
        let path = format!(
            "{}&since={since}&timeout={}",
            events_path(),
            EVENT_WAIT.as_secs()
        );
        let raw: Vec<RawEvent> = self.wait(&path).await?;
        Ok(raw
            .into_iter()
            .map(|event| (event.id, Event::from(event)))
            .collect())
    }

    /// The disk events after `since`, waiting up to a minute for one, with the newest ID.
    pub async fn changes(&self, since: u64) -> Result<(u64, Vec<Change>), Error> {
        let path = format!(
            "/rest/events/disk?since={since}&timeout={}",
            EVENT_WAIT.as_secs()
        );
        let raw: Vec<RawEvent> = self.wait(&path).await?;
        let newest = raw.iter().map(|event| event.id).max().unwrap_or(since);
        Ok((
            newest,
            raw.into_iter().filter_map(RawEvent::into_change).collect(),
        ))
    }

    async fn wait<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let body = self
            .http
            .send(Method::GET, path, None, EVENT_WAIT + PATIENCE)
            .await?;
        wire::parse(path, &body)
    }

    pub async fn pause_folder(&self, folder: &str, paused: bool) -> Result<(), Error> {
        let path = format!("/rest/config/folders/{}", escape(folder));
        self.patch(&path, &serde_json::json!({ "paused": paused }))
            .await
    }

    pub async fn pause_device(&self, device: &str, paused: bool) -> Result<(), Error> {
        let path = format!("/rest/config/devices/{}", escape(device));
        self.patch(&path, &serde_json::json!({ "paused": paused }))
            .await
    }

    /// Pauses or resumes every device.
    pub async fn pause_all(&self, paused: bool) -> Result<(), Error> {
        self.post(if paused {
            "/rest/system/pause"
        } else {
            "/rest/system/resume"
        })
        .await
    }

    /// Scans one folder, or all of them.
    pub async fn rescan(&self, folder: Option<&str>) -> Result<(), Error> {
        match folder {
            Some(folder) => {
                self.post(&format!("/rest/db/scan?folder={}", escape(folder)))
                    .await
            }
            None => self.post("/rest/db/scan").await,
        }
    }
}

fn events_path() -> String {
    format!("/rest/events?events={}", wire::EVENTS.join(","))
}
