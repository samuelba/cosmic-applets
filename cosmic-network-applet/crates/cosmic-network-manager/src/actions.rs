//! What the user can change. Each call returns once NetworkManager is done with it.

use std::collections::HashMap;
use std::time::Duration;

use cosmic_network_core::{Error, explain};
use futures::StreamExt;
use futures::stream::SelectAll;
use zbus::message::Type;
use zbus::names::{OwnedUniqueName, UniqueName};
use zbus::proxy::MethodFlags;
use zbus::{MatchRule, MessageStream, ObjectPath, OwnedObjectPath, Variant};

use crate::bus::{self, BLUEZ, NM, NM_PATH, queue};
use crate::tree::{ACTIVE, ADAPTER, PROFILE};
use crate::{Client, NewNetwork, watch};

const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";

/// How long to wait for a device's reason after its connection ended.
const DEVICE_REASON: Duration = Duration::from_millis(300);

/// Radios to switch. `None` leaves one as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub wwan: Option<bool>,
    pub bluetooth: Option<bool>,
}

/// Listens from before an activation is asked for, so that its end is not missed.
struct Attempt {
    signals: SelectAll<MessageStream>,
    owner: OwnedUniqueName,
}

impl Attempt {
    async fn new(client: &Client) -> Result<Self, Error> {
        let owner = bus::owner(&client.system, NM)
            .await
            .ok_or(Error::NotRunning)?;
        let signals = async {
            // Connections and devices in one stream, because their order tells which
            // connection a device's reason belongs to.
            let state_changes = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(NM)
                .member("StateChanged")
                .path_namespace(NM_PATH)
                .build()?;
            zbus::Result::Ok(futures::stream::select_all([
                bus::owner_changes(&client.system, NM).await?,
                MessageStream::for_match_rule(state_changes, &client.system, queue(256)).await?,
            ]))
        }
        .await
        .map_err(|e| bus::error(&e))?;
        Ok(Self { signals, owner })
    }

    /// Waits until `active` is up, or until it is clear why not.
    async fn finish(mut self, active: &str, device: Option<&str>) -> Result<(), Error> {
        let mut ended = None;
        let mut device_reason = None;
        loop {
            let message = if let Some(reason) = ended {
                if device_reason.is_some() || device.is_none() {
                    return Err(explain(reason, device_reason));
                }
                match tokio::time::timeout(DEVICE_REASON, self.signals.next()).await {
                    Ok(message) => message,
                    Err(_) => return Err(explain(reason, None)),
                }
            } else {
                self.signals.next().await
            };
            let Some(Ok(message)) = message else {
                return Err(Error::NotRunning);
            };
            if bus::owner_change(&message).is_some_and(|(name, _)| name == NM) {
                return Err(Error::NotRunning);
            }
            let header = message.header();
            if header.sender().map(UniqueName::as_str) != Some(self.owner.as_str()) {
                continue;
            }
            let path = header.path().map(ObjectPath::as_str);
            if path == Some(active) {
                match message.body().deserialize::<(u32, u32)>() {
                    Ok((2, _)) => return Ok(()),
                    Ok((4, reason)) => ended = Some(reason),
                    _ => {}
                }
            } else if path == device
                && let Ok((state, _, reason)) = message.body().deserialize::<(u32, u32, u32)>()
            {
                match state {
                    // It is starting: what it said about the connection before is over.
                    40..=99 => device_reason = None,
                    _ if reason != 0 => device_reason = device_reason.or(Some(reason)),
                    _ => {}
                }
            }
        }
    }
}

fn object(path: &str) -> Result<ObjectPath<'_>, Error> {
    ObjectPath::try_from(path).map_err(|e| Error::Failed(e.to_string()))
}

impl Client {
    async fn call<R>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::DynamicType),
    ) -> Result<R, Error>
    where
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        async {
            bus::proxy(&self.system, NM, path, interface)
                .await?
                .call_with_flags(method, MethodFlags::ALLOW_INTERACTIVE_AUTH, body)
                .await?
                .ok_or(zbus::Error::InvalidReply)
        }
        .await
        .map_err(|e| bus::error(&e))
    }

    /// Brings a profile up, on this device or wherever it fits. Whatever was up on the device
    /// makes room for it.
    pub async fn activate(&self, profile: &str, device: Option<&str>) -> Result<(), Error> {
        let attempt = Attempt::new(self).await?;
        let active: OwnedObjectPath = self
            .call(
                NM_PATH,
                NM,
                "ActivateConnection",
                &(
                    object(profile)?,
                    object(device.unwrap_or("/"))?,
                    object("/")?,
                ),
            )
            .await?;
        let chosen = match profile {
            "/" => self.profile_of(active.as_str()).await.ok(),
            _ => None,
        };
        let result = attempt.finish(active.as_str(), device).await;
        if let Err(error) = &result {
            let login = matches!(error, Error::Activation { login: true, .. });
            self.agent
                .failed(chosen.as_deref().unwrap_or(profile), login);
        }
        result
    }

    /// Brings an interface up with the profile that NetworkManager thinks best, which is the
    /// one used last.
    pub async fn connect_device(&self, device: &str) -> Result<(), Error> {
        self.activate("/", Some(device)).await
    }

    /// The profile of an active connection, for when NetworkManager chose it.
    async fn profile_of(&self, active: &str) -> zbus::Result<String> {
        let profile: OwnedObjectPath = bus::proxy(&self.system, NM, active, ACTIVE)
            .await?
            .get_property("Connection")
            .await?;
        Ok(profile.to_string())
    }

    /// Connects to a network without a profile and saves one for it. When it does not come up,
    /// the new profile is removed again.
    pub async fn join(&self, network: &NewNetwork) -> Result<(), Error> {
        let attempt = Attempt::new(self).await?;
        let (profile, active): (OwnedObjectPath, OwnedObjectPath) = self
            .call(
                NM_PATH,
                NM,
                "AddAndActivateConnection",
                &(
                    network.settings(),
                    object(&network.device)?,
                    object(&network.access_point)?,
                ),
            )
            .await?;
        let result = attempt.finish(active.as_str(), Some(&network.device)).await;
        match &result {
            Ok(()) => {}
            // After a restart the path may name another profile.
            Err(Error::NotRunning) => self.agent.failed(profile.as_str(), false),
            Err(_) => {
                self.agent.failed(profile.as_str(), false);
                let deleted: Result<(), Error> =
                    self.call(profile.as_str(), PROFILE, "Delete", &()).await;
                if let Err(e) = deleted {
                    tracing::warn!("the profile of the failed attempt stays: {e}");
                }
            }
        }
        result
    }

    /// Takes an interface down, and keeps it down until the user wants it again.
    pub async fn disconnect(&self, device: &str) -> Result<(), Error> {
        self.call(device, DEVICE, "Disconnect", &()).await
    }

    /// Ends one active connection, such as a VPN.
    pub async fn deactivate(&self, active: &str) -> Result<(), Error> {
        self.call(NM_PATH, NM, "DeactivateConnection", &(object(active)?,))
            .await
    }

    /// Looks for Wi-Fi networks. NetworkManager refuses when it has just looked.
    pub async fn scan(&self, device: &str) {
        let options = HashMap::<&str, Variant<'_>>::new();
        // Nobody asked for it in words, so it must not bring up a question for a password.
        let asked: zbus::Result<()> = async {
            bus::proxy(&self.system, NM, device, WIRELESS)
                .await?
                .call("RequestScan", &(options,))
                .await
        }
        .await;
        if let Err(e) = asked {
            tracing::debug!("no scan: {e}");
        }
    }

    /// Switches radios. One that does not switch does not keep the others from it.
    pub async fn set_radios(&self, radios: Radios) -> Result<(), Error> {
        let mut result = Ok(());
        for (name, on) in [
            ("WirelessEnabled", radios.wifi),
            ("WwanEnabled", radios.wwan),
        ] {
            if let Some(on) = on {
                result = result.and(self.set(NM, NM_PATH, NM, name, on).await);
            }
        }
        if let Some(on) = radios.bluetooth {
            result = result.and(self.set_bluetooth(on).await);
        }
        result
    }

    async fn set(
        &self,
        service: &str,
        path: &str,
        interface: &str,
        name: &str,
        on: bool,
    ) -> Result<(), Error> {
        async {
            bus::proxy(&self.system, service, path, interface)
                .await?
                .set_property(name, on)
                .await
                .map_err(zbus::Error::from)
        }
        .await
        .map_err(|e| bus::error(&e))
    }

    async fn set_bluetooth(&self, on: bool) -> Result<(), Error> {
        let Some(owner) = bus::owner(&self.system, BLUEZ).await else {
            return Ok(());
        };
        let objects = watch::objects(&self.system, owner.as_str(), "/")
            .await
            .map_err(|e| bus::error(&e))?;
        let mut result = Ok(());
        for (path, interfaces) in objects {
            if interfaces.keys().any(|name| name.as_str() == ADAPTER) {
                let set = self.set(BLUEZ, path.as_str(), ADAPTER, "Powered", on).await;
                result = result.and(set);
            }
        }
        result
    }
}
