//! Follows NetworkManager: one full read at the start, then only its signals.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use cosmic_network_core::{Error, Profile, Snapshot};
use futures::StreamExt;
use futures::future::join_all;
use futures::stream::SelectAll;
use zbus::fdo::ManagedObjects;
use zbus::message::{Message, Type};
use zbus::names::{OwnedUniqueName, UniqueName};
use zbus::proxy::MethodFlags;
use zbus::{Connection, MatchRule, MessageStream};

use crate::bus::{self, BLUEZ, NM, Settings, queue};
use crate::tree::{Change, PROFILE, Tree, snapshot};
use crate::{Client, agent::Agent, profile};

/// Signals come in bursts. One snapshot for each burst is enough.
const BURST: Duration = Duration::from_millis(80);
/// A service that has its name but does not answer yet is asked again.
const RETRY: Duration = Duration::from_secs(1);
/// Room for a Wi-Fi scan's worth of signals while profiles are read.
const SIGNALS: usize = 1024;

#[derive(Debug)]
struct Service {
    name: &'static str,
    /// Where its object manager is.
    root: &'static str,
    owner: Option<OwnedUniqueName>,
    tree: Tree,
    /// The tree has to be read in full.
    stale: bool,
}

impl Service {
    fn new(name: &'static str, root: &'static str) -> Self {
        Self {
            name,
            root,
            owner: None,
            tree: Tree::default(),
            stale: true,
        }
    }

    async fn read(&mut self, bus: &Connection) {
        self.tree.clear();
        self.owner = bus::owner(bus, self.name).await;
        let Some(owner) = &self.owner else {
            self.stale = false;
            return;
        };
        match objects(bus, owner.as_str(), self.root).await {
            Ok(objects) => {
                self.tree.fill(objects);
                self.stale = false;
            }
            Err(e) => {
                tracing::warn!("{} does not list its objects: {e}", self.name);
                self.owner = None;
            }
        }
    }
}

/// Everything a service shows, in one call that does not start it.
pub(crate) async fn objects(
    bus: &Connection,
    service: &str,
    root: &str,
) -> zbus::Result<ManagedObjects> {
    bus::proxy(bus, service, root, "org.freedesktop.DBus.ObjectManager")
        .await?
        .call_with_flags("GetManagedObjects", MethodFlags::NO_AUTO_START, &())
        .await
        .map(Option::unwrap_or_default)
}

/// NetworkManager's state, as it changes.
#[derive(Debug)]
pub struct Watch {
    bus: Connection,
    agent: Agent,
    signals: SelectAll<MessageStream>,
    nm: Service,
    bluez: Service,
    profiles: BTreeMap<String, Profile>,
    unread: BTreeSet<String>,
    last: Option<Snapshot>,
}

impl Client {
    pub async fn watch(&self) -> Result<Watch, Error> {
        Watch::new(self.system.clone(), self.agent.clone())
            .await
            .map_err(|e| bus::error(&e))
    }
}

impl Watch {
    async fn new(bus: Connection, agent: Agent) -> zbus::Result<Self> {
        let all_of = |service, root| {
            MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(service)
                .path_namespace(root)
                .build()
        };
        let signals = futures::stream::select_all([
            bus::owner_changes(&bus, NM).await?,
            bus::owner_changes(&bus, BLUEZ).await?,
            MessageStream::for_match_rule(all_of(NM, "/org/freedesktop")?, &bus, queue(SIGNALS))
                .await?,
            MessageStream::for_match_rule(
                MatchRule::builder()
                    .msg_type(Type::Signal)
                    .sender(BLUEZ)
                    .interface("org.freedesktop.DBus.Properties")
                    .add_arg(crate::tree::ADAPTER)
                    .build()?,
                &bus,
                queue(64),
            )
            .await?,
            MessageStream::for_match_rule(
                MatchRule::builder()
                    .msg_type(Type::Signal)
                    .sender(BLUEZ)
                    .interface("org.freedesktop.DBus.ObjectManager")
                    .build()?,
                &bus,
                queue(SIGNALS),
            )
            .await?,
        ]);
        Ok(Self {
            bus,
            agent,
            signals,
            nm: Service::new(NM, "/org/freedesktop"),
            bluez: Service::new(BLUEZ, "/"),
            profiles: BTreeMap::new(),
            unread: BTreeSet::new(),
            last: None,
        })
    }

    /// The state when it is another one than last time. `None` once the bus is gone.
    pub async fn next(&mut self) -> Option<Snapshot> {
        loop {
            self.refresh().await;
            let snapshot = snapshot(
                &self.nm.tree,
                &self.bluez.tree,
                self.nm.owner.is_some(),
                &self.profiles,
            );
            if self.last.as_ref() != Some(&snapshot) {
                self.agent.settle(&snapshot);
                self.last = Some(snapshot.clone());
                return Some(snapshot);
            }
            self.wait().await?;
        }
    }

    async fn refresh(&mut self) {
        if self.bluez.stale {
            self.bluez.read(&self.bus).await;
        }
        if self.nm.stale {
            self.nm.read(&self.bus).await;
            self.profiles.clear();
            self.unread = self
                .nm
                .tree
                .with(PROFILE)
                .map(|(path, _)| path.to_owned())
                .collect();
        }
        let tree = &self.nm.tree;
        self.profiles.retain(|path, _| tree.has(path));
        self.unread.retain(|path| tree.has(path));
        self.read_profiles().await;
    }

    async fn read_profiles(&mut self) {
        let read = join_all(self.unread.iter().map(async |path| {
            let settings: zbus::Result<Settings> =
                async { self.profile(path).await?.call("GetSettings", &()).await }.await;
            let profile = settings
                .inspect_err(|e| tracing::debug!("profile left out: {e}"))
                .ok()
                .and_then(|settings| profile::parse(path, &settings));
            (path.clone(), profile)
        }))
        .await;
        for (path, profile) in read {
            match profile {
                Some(profile) => self.profiles.insert(path, profile),
                None => self.profiles.remove(&path),
            };
        }
        self.unread.clear();
    }

    async fn profile<'a>(&self, path: &'a str) -> zbus::Result<zbus::Proxy<'a>> {
        bus::proxy(&self.bus, NM, path, PROFILE).await
    }

    /// Waits for a change, and then for the rest of its burst.
    async fn wait(&mut self) -> Option<()> {
        loop {
            let message = if self.nm.stale || self.bluez.stale {
                match tokio::time::timeout(RETRY, self.signals.next()).await {
                    Ok(message) => message?,
                    Err(_) => return Some(()),
                }
            } else {
                self.signals.next().await?
            };
            if message.is_ok_and(|message| self.apply(&message)) {
                break;
            }
        }
        let end = tokio::time::Instant::now() + BURST;
        while let Ok(message) = tokio::time::timeout_at(end, self.signals.next()).await {
            if let Ok(message) = message? {
                self.apply(&message);
            }
        }
        Some(())
    }

    fn apply(&mut self, message: &Message) -> bool {
        if let Some((name, _)) = bus::owner_change(message) {
            if name == NM {
                self.nm.stale = true;
                self.agent.restart();
            } else {
                self.bluez.stale = true;
            }
            return true;
        }
        let header = message.header();
        // The bus checks the service for a rule, but every rule of this program gets the
        // messages that any of them lets in.
        let from = |service: &Service| {
            service.owner.is_some()
                && header.sender().map(UniqueName::as_str)
                    == service.owner.as_ref().map(|owner| owner.as_str())
        };
        let change = if from(&self.nm) {
            self.nm.tree.apply(message)
        } else if from(&self.bluez) {
            self.bluez.tree.apply(message)
        } else {
            None
        };
        match change {
            Some(Change::Profile(path)) => self.unread.insert(path),
            Some(Change::Values) => true,
            None => false,
        }
    }
}
