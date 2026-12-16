//! What the popup shows: the interfaces with their profiles, the Wi-Fi networks and the VPNs.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::snapshot::{
    AccessPoint, Active, ActiveState, Addresses, Connectivity, Device, DeviceKind, DeviceState,
    KeyKind, Profile, ProfileKind, Security, Snapshot, Ssid,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfaceKind {
    /// Ethernet, and a bridge, bond or VLAN that leads to the internet.
    Wired,
    Wifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    Connected,
    Connecting,
    Disconnecting,
    #[default]
    Disconnected,
    /// No cable.
    Unplugged,
    /// The radio is off, or the hardware is not ready.
    Unavailable,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Connecting => "Connecting…",
            Self::Disconnecting => "Disconnecting…",
            Self::Disconnected => "Not connected",
            Self::Unplugged => "Cable unplugged",
            Self::Unavailable => "Unavailable",
        }
    }

    /// It is up or on its way up.
    pub fn is_on(self) -> bool {
        matches!(self, Self::Connected | Self::Connecting)
    }
}

/// A profile to choose for an interface or a network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub profile: String,
    pub uuid: String,
    pub name: String,
    pub active: bool,
    /// NetworkManager would activate it now.
    pub usable: bool,
}

/// The access points that share a name and a kind of key, as one interface sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: Ssid,
    pub security: Security,
    /// The strongest access point, or the one in use.
    pub access_point: String,
    pub strength: u8,
    pub active: bool,
    pub saved: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub device: String,
    pub name: String,
    pub kind: InterfaceKind,
    /// A port or a radio, and not a bridge, bond or VLAN, which is gone once it is down.
    pub physical: bool,
    pub status: Status,
    /// The active profile's name, or the Wi-Fi network's.
    pub connection: Option<String>,
    pub profiles: Vec<Choice>,
    pub networks: Vec<Network>,
    pub speed_mbps: u32,
    pub strength: Option<u8>,
    pub hw_address: String,
    pub addresses: Addresses,
    /// It has the default route.
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vpn {
    pub profile: String,
    pub uuid: String,
    pub name: String,
    pub status: Status,
    /// The active connection, to end it.
    pub active: Option<String>,
    pub addresses: Addresses,
    pub primary: bool,
}

/// Which radios are on. `None` stands for one that is not there, or that stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub wwan: Option<bool>,
    pub bluetooth: Option<bool>,
}

impl Radios {
    fn map(self, change: impl Fn(Option<bool>) -> Option<bool>) -> Self {
        Self {
            wifi: change(self.wifi),
            wwan: change(self.wwan),
            bluetooth: change(self.bluetooth),
        }
    }

    /// Only those that are on.
    #[must_use]
    pub fn on(self) -> Self {
        self.map(|radio| radio.filter(|on| *on))
    }

    /// The same radios, all on or all off.
    #[must_use]
    pub fn switched(self, on: bool) -> Self {
        self.map(|radio| radio.map(|_| on))
    }

    /// There are radios, and every one is off.
    pub fn is_airplane(self) -> bool {
        self != Self::default() && self.on() == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Overview {
    pub running: bool,
    pub has_wifi: bool,
    pub wifi_enabled: bool,
    pub wifi_hardware_enabled: bool,
    /// Every radio there is, is off.
    pub airplane: bool,
    pub radios: Radios,
    pub connectivity: Connectivity,
    /// The page to sign in on, when the network wants that first.
    pub sign_in: Option<String>,
    pub interfaces: Vec<Interface>,
    pub vpns: Vec<Vpn>,
}

/// Whether a profile is for this interface: the right type, and no other interface or hardware
/// named in it. NetworkManager's own list of available profiles is empty without a cable, so it
/// cannot answer this.
pub fn fits(profile: &Profile, device: &Device) -> bool {
    let same_kind = matches!(
        (profile.kind, device.kind),
        (ProfileKind::Ethernet, DeviceKind::Ethernet) | (ProfileKind::Wifi, DeviceKind::Wifi)
    );
    let hardware = if device.permanent_hw_address.is_empty() {
        &device.hw_address
    } else {
        &device.permanent_hw_address
    };
    same_kind
        && profile
            .interface
            .as_ref()
            .is_none_or(|name| *name == device.interface)
        && profile
            .mac_address
            .as_ref()
            .is_none_or(|mac| mac.eq_ignore_ascii_case(hardware))
        && !profile
            .mac_denylist
            .iter()
            .any(|mac| mac.eq_ignore_ascii_case(hardware))
}

/// The link speed for people: `2.5 Gbps`. Nothing when it is not known.
pub fn speed_text(mbps: u32) -> Option<String> {
    let in_units = |unit: u32, name: &str| {
        let tenths = (u64::from(mbps) * 10 + u64::from(unit) / 2) / u64::from(unit);
        if tenths.is_multiple_of(10) {
            format!("{} {name}", tenths / 10)
        } else {
            format!("{}.{} {name}", tenths / 10, tenths % 10)
        }
    };
    match mbps {
        0 => None,
        1..1_000 => Some(format!("{mbps} Mbps")),
        1_000..1_000_000 => Some(in_units(1_000, "Gbps")),
        _ => Some(in_units(1_000_000, "Tbps")),
    }
}

fn by_name(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_lowercase()
        .cmp(&right.to_lowercase())
        .then_with(|| left.cmp(right))
}

fn choice(profile: &Profile, device: &Device, active: Option<&Active>) -> Choice {
    Choice {
        profile: profile.path.clone(),
        uuid: profile.uuid.clone(),
        name: profile.name.clone(),
        active: active.is_some_and(|active| active.uuid == profile.uuid),
        usable: device.available.contains(&profile.path),
    }
}

fn choices<'a>(
    profiles: impl Iterator<Item = &'a Profile>,
    device: &Device,
    active: Option<&Active>,
) -> Vec<Choice> {
    let mut choices: Vec<Choice> = profiles
        .map(|profile| choice(profile, device, active))
        .collect();
    choices.sort_by(|a, b| by_name(&a.name, &b.name).then_with(|| a.uuid.cmp(&b.uuid)));
    choices
}

fn networks(device: &Device, profiles: &[&Profile], active: Option<&Active>) -> Vec<Network> {
    let mut groups: BTreeMap<(&Ssid, KeyKind), Vec<&AccessPoint>> = BTreeMap::new();
    for point in &device.access_points {
        if !point.ssid.is_hidden() {
            groups
                .entry((&point.ssid, point.security.key_kind()))
                .or_default()
                .push(point);
        }
    }
    let mut networks: Vec<Network> = groups
        .into_iter()
        .filter_map(|((ssid, key_kind), points)| {
            let in_use = points
                .iter()
                .find(|point| device.active_access_point.as_ref() == Some(&point.path));
            let shown = in_use.or_else(|| points.iter().max_by_key(|point| point.strength))?;
            let saved = profiles.iter().copied().filter(|profile| {
                profile.ssid.as_ref() == Some(ssid)
                    && profile.key_kind == key_kind
                    && profile.bssid.as_ref().is_none_or(|bssid| {
                        points
                            .iter()
                            .any(|point| point.bssid.eq_ignore_ascii_case(bssid))
                    })
            });
            Some(Network {
                ssid: ssid.clone(),
                security: shown.security,
                access_point: shown.path.clone(),
                strength: shown.strength,
                active: in_use.is_some(),
                saved: choices(saved, device, active),
            })
        })
        .collect();
    networks.sort_by_key(|network| {
        (
            !network.active,
            network.saved.is_empty(),
            Reverse(network.strength),
            network.ssid.clone(),
        )
    });
    networks
}

fn interface_status(device: &Device) -> Status {
    match device.state {
        DeviceState::Connected => Status::Connected,
        DeviceState::Connecting => Status::Connecting,
        DeviceState::Disconnecting => Status::Disconnecting,
        DeviceState::Unavailable if device.carrier == Some(false) => Status::Unplugged,
        DeviceState::Unavailable | DeviceState::Unmanaged => Status::Unavailable,
        DeviceState::Disconnected | DeviceState::Failed => Status::Disconnected,
    }
}

fn interface(snapshot: &Snapshot, device: &Device) -> Option<Interface> {
    if device.state == DeviceState::Unmanaged {
        return None;
    }
    let active = device
        .active
        .as_ref()
        .and_then(|path| snapshot.active.iter().find(|active| active.path == *path));
    let kind = match device.kind {
        DeviceKind::Ethernet => InterfaceKind::Wired,
        DeviceKind::Wifi => InterfaceKind::Wifi,
        // Containers and virtual machines have bridges too, but those lead nowhere.
        DeviceKind::Bridge | DeviceKind::Bond | DeviceKind::Vlan
            if active.is_some_and(|active| active.addresses.gateway.is_some()) =>
        {
            InterfaceKind::Wired
        }
        _ => return None,
    };
    let fitting: Vec<&Profile> = snapshot
        .profiles
        .iter()
        .filter(|profile| {
            fits(profile, device) || active.is_some_and(|active| active.uuid == profile.uuid)
        })
        .collect();
    let networks = networks(device, &fitting, active);
    let in_use = networks.iter().find(|network| network.active);
    let status = interface_status(device);
    Some(Interface {
        device: device.path.clone(),
        name: device.interface.clone(),
        kind,
        physical: matches!(device.kind, DeviceKind::Ethernet | DeviceKind::Wifi),
        status,
        connection: in_use
            .map(|network| network.ssid.to_string())
            .or_else(|| active.map(|active| active.name.clone())),
        strength: in_use.map(|network| network.strength),
        profiles: choices(fitting.into_iter(), device, active),
        networks,
        speed_mbps: if status == Status::Connected {
            device.speed_mbps
        } else {
            0
        },
        hw_address: device.hw_address.clone(),
        addresses: active
            .map(|active| active.addresses.clone())
            .unwrap_or_default(),
        primary: active.is_some_and(|active| snapshot.primary.as_ref() == Some(&active.path)),
    })
}

fn vpn(snapshot: &Snapshot, profile: &Profile) -> Option<Vpn> {
    if !matches!(profile.kind, ProfileKind::Vpn | ProfileKind::WireGuard) {
        return None;
    }
    let active = snapshot.active.iter().find(|active| {
        active.uuid == profile.uuid && !active.external && active.state != ActiveState::Deactivated
    });
    Some(Vpn {
        profile: profile.path.clone(),
        uuid: profile.uuid.clone(),
        name: profile.name.clone(),
        status: active.map_or(Status::Disconnected, |active| match active.state {
            ActiveState::Activated => Status::Connected,
            ActiveState::Deactivating => Status::Disconnecting,
            _ => Status::Connecting,
        }),
        active: active.map(|active| active.path.clone()),
        addresses: active
            .map(|active| active.addresses.clone())
            .unwrap_or_default(),
        primary: active.is_some_and(|active| snapshot.primary.as_ref() == Some(&active.path)),
    })
}

impl Overview {
    pub fn new(snapshot: &Snapshot) -> Self {
        let has = |kind| snapshot.devices.iter().any(|device| device.kind == kind);
        let has_wifi = has(DeviceKind::Wifi);
        let radios = Radios {
            wifi: has_wifi.then_some(snapshot.wifi_enabled),
            wwan: has(DeviceKind::Modem).then_some(snapshot.wwan_enabled),
            bluetooth: snapshot.bluetooth_enabled,
        };
        let mut interfaces: Vec<Interface> = snapshot
            .devices
            .iter()
            .filter_map(|device| interface(snapshot, device))
            .collect();
        interfaces.sort_by(|a, b| {
            (a.kind == InterfaceKind::Wifi)
                .cmp(&(b.kind == InterfaceKind::Wifi))
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut vpns: Vec<Vpn> = snapshot
            .profiles
            .iter()
            .filter_map(|profile| vpn(snapshot, profile))
            .collect();
        vpns.sort_by(|a, b| by_name(&a.name, &b.name).then_with(|| a.uuid.cmp(&b.uuid)));
        Self {
            running: snapshot.running,
            has_wifi,
            wifi_enabled: snapshot.wifi_enabled,
            wifi_hardware_enabled: snapshot.wifi_hardware_enabled,
            airplane: radios.is_airplane(),
            radios,
            connectivity: snapshot.connectivity,
            sign_in: snapshot
                .check_page
                .clone()
                .filter(|_| snapshot.connectivity == Connectivity::Portal),
            interfaces,
            vpns,
        }
    }

    pub fn interface(&self, device: &str) -> Option<&Interface> {
        self.interfaces
            .iter()
            .find(|interface| interface.device == device)
    }

    pub fn vpn(&self, uuid: &str) -> Option<&Vpn> {
        self.vpns.iter().find(|vpn| vpn.uuid == uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_read_well() {
        assert_eq!(speed_text(0), None);
        assert_eq!(speed_text(100).as_deref(), Some("100 Mbps"));
        assert_eq!(speed_text(1_000).as_deref(), Some("1 Gbps"));
        assert_eq!(speed_text(2_500).as_deref(), Some("2.5 Gbps"));
        assert_eq!(speed_text(1_000_000).as_deref(), Some("1 Tbps"));
    }

    #[test]
    fn airplane_mode_remembers_what_was_on() {
        let before = Radios {
            wifi: Some(true),
            wwan: None,
            bluetooth: Some(false),
        };
        assert!(!before.is_airplane() && !Radios::default().is_airplane());
        assert!(before.switched(false).is_airplane());
        assert_eq!(
            before.on(),
            Radios {
                wifi: Some(true),
                ..Radios::default()
            }
        );
    }

    #[test]
    fn states_have_labels() {
        assert_eq!(Status::Unplugged.label(), "Cable unplugged");
        assert!(Status::Connecting.is_on() && !Status::Disconnecting.is_on());
    }
}
