//! A service's objects, kept current from its signals.

use std::collections::{BTreeMap, HashMap};
use std::net::Ipv6Addr;

use cosmic_network_core::{
    AccessPoint, Active, ActiveState, Addresses, Connectivity, Device, DeviceKind, DeviceState,
    Profile, ProfileKind, Security, Snapshot, Ssid,
};
use zbus::fdo::ManagedObjects;
use zbus::message::Message;
use zbus::{OwnedObjectPath, OwnedVariant};

use crate::bus::{NM, NM_PATH, Properties, get};

const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub(crate) const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6: &str = "org.freedesktop.NetworkManager.IP6Config";
pub(crate) const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub(crate) const ADAPTER: &str = "org.bluez.Adapter1";

const KEPT: [&str; 10] = [
    NM,
    DEVICE,
    WIRED,
    WIRELESS,
    ACCESS_POINT,
    ACTIVE,
    IP4,
    IP6,
    PROFILE,
    ADAPTER,
];

/// `NMActivationStateFlags`: another program made the connection.
const EXTERNAL: u32 = 0x80;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Values,
    /// This profile has to be read again.
    Profile(String),
}

#[derive(Debug, Default)]
pub(crate) struct Tree(BTreeMap<String, HashMap<String, Properties>>);

impl Tree {
    pub(crate) fn fill(&mut self, objects: ManagedObjects) {
        self.0.clear();
        for (path, interfaces) in objects {
            self.add(
                path.as_str(),
                interfaces
                    .into_iter()
                    .map(|(name, values)| (name.to_string(), values)),
            );
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// Takes in a signal. `None` when it changes nothing that is kept.
    pub(crate) fn apply(&mut self, message: &Message) -> Option<Change> {
        let header = message.header();
        let path = header.path()?.as_str();
        let body = message.body();
        match (header.interface()?.as_str(), header.member()?.as_str()) {
            ("org.freedesktop.DBus.Properties", "PropertiesChanged") => {
                let (interface, changed, gone): (String, Properties, Vec<String>) =
                    body.deserialize().ok()?;
                let values = self.0.get_mut(path)?.get_mut(&interface)?;
                values.extend(changed);
                for name in gone {
                    values.remove(&name);
                }
                Some(Change::Values)
            }
            ("org.freedesktop.DBus.ObjectManager", "InterfacesAdded") => {
                let (path, interfaces): (OwnedObjectPath, HashMap<String, Properties>) =
                    body.deserialize().ok()?;
                let profile = interfaces.contains_key(PROFILE);
                self.add(path.as_str(), interfaces.into_iter()).then(|| {
                    if profile {
                        Change::Profile(path.to_string())
                    } else {
                        Change::Values
                    }
                })
            }
            ("org.freedesktop.DBus.ObjectManager", "InterfacesRemoved") => {
                let (path, interfaces): (OwnedObjectPath, Vec<String>) = body.deserialize().ok()?;
                let object = self.0.get_mut(path.as_str())?;
                object.retain(|name, _| !interfaces.contains(name));
                if object.is_empty() {
                    self.0.remove(path.as_str());
                }
                Some(Change::Values)
            }
            (PROFILE, "Updated") => Some(Change::Profile(path.to_owned())),
            _ => None,
        }
    }

    fn add(&mut self, path: &str, interfaces: impl Iterator<Item = (String, Properties)>) -> bool {
        let mut kept = interfaces
            .filter(|(name, _)| KEPT.contains(&name.as_str()))
            .peekable();
        if kept.peek().is_none() {
            return false;
        }
        self.0.entry(path.to_owned()).or_default().extend(kept);
        true
    }

    pub(crate) fn has(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }

    /// Every object with `interface`, with its values there.
    pub(crate) fn with<'a>(
        &'a self,
        interface: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a Properties)> {
        self.0.iter().filter_map(move |(path, interfaces)| {
            interfaces
                .get(interface)
                .map(|values| (path.as_str(), values))
        })
    }

    fn read<T: TryFrom<OwnedVariant>>(&self, path: &str, interface: &str, key: &str) -> Option<T> {
        get(self.0.get(path)?.get(interface)?, key)
    }
}

/// An object path that names something: NetworkManager writes `/` for nothing.
fn path(values: &Properties, key: &str) -> Option<String> {
    get::<OwnedObjectPath>(values, key)
        .map(|path| path.to_string())
        .filter(|path| path != "/")
}

fn paths(values: &Properties, key: &str) -> Vec<String> {
    get::<Vec<OwnedObjectPath>>(values, key)
        .unwrap_or_default()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn text(values: &Properties, key: &str) -> String {
    get(values, key).unwrap_or_default()
}

fn addresses(nm: &Tree, active: &Properties) -> Addresses {
    let values = |key, interface| {
        path(active, key).and_then(|path| nm.0.get(&path).and_then(|object| object.get(interface)))
    };
    let (ip4, ip6) = (values("Ip4Config", IP4), values("Ip6Config", IP6));
    let listed = |values: Option<&Properties>, key| -> Vec<String> {
        values
            .and_then(|values| get::<Vec<Properties>>(values, key))
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| get(entry, "address"))
            .collect()
    };
    let gateway = |values: Option<&Properties>| {
        values
            .map(|values| text(values, "Gateway"))
            .filter(|gateway| !gateway.is_empty())
    };
    let mut ip6_addresses = listed(ip6, "AddressData");
    ip6_addresses.sort_by_key(|address| address.starts_with("fe80:"));
    let mut dns = listed(ip4, "NameserverData");
    dns.extend(
        ip6.and_then(|values| get::<Vec<Vec<u8>>>(values, "Nameservers"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|bytes| <[u8; 16]>::try_from(bytes).ok())
            .map(|bytes| Ipv6Addr::from(bytes).to_string()),
    );
    Addresses {
        ip4: listed(ip4, "AddressData"),
        ip6: ip6_addresses,
        gateway: gateway(ip4).or_else(|| gateway(ip6)),
        dns,
    }
}

fn access_point(nm: &Tree, path: &str) -> Option<AccessPoint> {
    let values = nm.0.get(path)?.get(ACCESS_POINT)?;
    let flags = |key| get(values, key).unwrap_or_default();
    Some(AccessPoint {
        path: path.to_owned(),
        ssid: Ssid(get(values, "Ssid").unwrap_or_default()),
        bssid: text(values, "HwAddress"),
        strength: get(values, "Strength").unwrap_or_default(),
        security: Security::from_flags(flags("Flags"), flags("WpaFlags"), flags("RsnFlags")),
    })
}

fn device(nm: &Tree, device_path: &str, values: &Properties) -> Device {
    let wired_mbps = nm.read::<u32>(device_path, WIRED, "Speed");
    let wifi_kbps = nm.read::<u32>(device_path, WIRELESS, "Bitrate");
    let own = |key| {
        nm.read::<String>(device_path, WIRED, key)
            .or_else(|| nm.read(device_path, WIRELESS, key))
    };
    let radio =
        nm.0.get(device_path)
            .and_then(|object| object.get(WIRELESS));
    Device {
        path: device_path.to_owned(),
        interface: text(values, "Interface"),
        kind: DeviceKind::from(get::<u32>(values, "DeviceType").unwrap_or_default()),
        state: DeviceState::from(get::<u32>(values, "State").unwrap_or_default()),
        hw_address: get(values, "HwAddress")
            .or_else(|| own("HwAddress"))
            .unwrap_or_default(),
        permanent_hw_address: own("PermHwAddress").unwrap_or_default(),
        carrier: nm.read(device_path, WIRED, "Carrier"),
        speed_mbps: wired_mbps
            .or_else(|| wifi_kbps.map(|kbps| kbps / 1000))
            .unwrap_or_default(),
        active: path(values, "ActiveConnection"),
        available: paths(values, "AvailableConnections"),
        access_points: radio
            .map(|radio| paths(radio, "AccessPoints"))
            .unwrap_or_default()
            .iter()
            .filter_map(|path| access_point(nm, path))
            .collect(),
        active_access_point: radio.and_then(|radio| path(radio, "ActiveAccessPoint")),
    }
}

fn active(nm: &Tree, active_path: &str, values: &Properties) -> Active {
    Active {
        path: active_path.to_owned(),
        uuid: text(values, "Uuid"),
        name: text(values, "Id"),
        kind: ProfileKind::from(text(values, "Type").as_str()),
        state: ActiveState::from(get::<u32>(values, "State").unwrap_or_default()),
        profile: path(values, "Connection").unwrap_or_default(),
        devices: paths(values, "Devices"),
        external: get::<u32>(values, "StateFlags").unwrap_or_default() & EXTERNAL != 0,
        addresses: addresses(nm, values),
    }
}

pub(crate) fn snapshot(
    nm: &Tree,
    bluez: &Tree,
    running: bool,
    profiles: &BTreeMap<String, Profile>,
) -> Snapshot {
    let on = |key| nm.read(NM_PATH, NM, key).unwrap_or(false);
    let adapters: Vec<bool> = bluez
        .with(ADAPTER)
        .map(|(_, values)| get(values, "Powered").unwrap_or(false))
        .collect();
    Snapshot {
        running,
        wifi_enabled: on("WirelessEnabled"),
        wifi_hardware_enabled: on("WirelessHardwareEnabled"),
        wwan_enabled: on("WwanEnabled"),
        bluetooth_enabled: (!adapters.is_empty()).then(|| adapters.contains(&true)),
        connectivity: Connectivity::from(
            nm.read::<u32>(NM_PATH, NM, "Connectivity")
                .unwrap_or_default(),
        ),
        check_page: nm
            .read(NM_PATH, NM, "ConnectivityCheckUri")
            .filter(|page: &String| !page.is_empty()),
        primary: nm
            .with(NM)
            .next()
            .and_then(|(_, values)| path(values, "PrimaryConnection")),
        devices: nm
            .with(DEVICE)
            .map(|(path, values)| device(nm, path, values))
            .collect(),
        active: nm
            .with(ACTIVE)
            .map(|(path, values)| active(nm, path, values))
            .collect(),
        profiles: profiles
            .iter()
            .filter(|(path, _)| nm.has(path))
            .map(|(_, profile)| profile.clone())
            .collect(),
    }
}
