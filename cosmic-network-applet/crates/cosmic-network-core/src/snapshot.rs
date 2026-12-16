//! What NetworkManager says, as plain data. Objects name each other by their D-Bus path.

use std::fmt;
use std::net::Ipv6Addr;

/// Whether the internet can be reached, as NetworkManager's check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Connectivity {
    #[default]
    Unknown,
    None,
    /// A captive portal wants a sign-in first.
    Portal,
    Limited,
    Full,
}

impl From<u32> for Connectivity {
    fn from(value: u32) -> Self {
        match value {
            1 => Self::None,
            2 => Self::Portal,
            3 => Self::Limited,
            4 => Self::Full,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceKind {
    Ethernet,
    Wifi,
    Modem,
    Bond,
    Vlan,
    Bridge,
    /// Tunnels, container interfaces and everything else the applet leaves out.
    #[default]
    Other,
}

impl From<u32> for DeviceKind {
    fn from(value: u32) -> Self {
        match value {
            1 => Self::Ethernet,
            2 => Self::Wifi,
            8 => Self::Modem,
            10 | 15 => Self::Bond,
            11 => Self::Vlan,
            13 => Self::Bridge,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceState {
    #[default]
    Unmanaged,
    /// No cable, no radio, or no driver yet.
    Unavailable,
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Failed,
}

impl From<u32> for DeviceState {
    fn from(value: u32) -> Self {
        match value {
            20..=29 => Self::Unavailable,
            30..=39 => Self::Disconnected,
            40..=99 => Self::Connecting,
            100..=109 => Self::Connected,
            110..=119 => Self::Disconnecting,
            120 => Self::Failed,
            _ => Self::Unmanaged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveState {
    #[default]
    Unknown,
    Activating,
    Activated,
    Deactivating,
    Deactivated,
}

impl From<u32> for ActiveState {
    fn from(value: u32) -> Self {
        match value {
            1 => Self::Activating,
            2 => Self::Activated,
            3 => Self::Deactivating,
            4 => Self::Deactivated,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProfileKind {
    Ethernet,
    Wifi,
    /// A VPN that a NetworkManager plugin runs, such as OpenVPN.
    Vpn,
    WireGuard,
    #[default]
    Other,
}

impl From<&str> for ProfileKind {
    fn from(value: &str) -> Self {
        match value {
            "802-3-ethernet" => Self::Ethernet,
            "802-11-wireless" => Self::Wifi,
            "vpn" => Self::Vpn,
            "wireguard" => Self::WireGuard,
            _ => Self::Other,
        }
    }
}

/// A network's name. Any bytes are allowed, so it is shown with the unreadable ones replaced.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Ssid(pub Vec<u8>);

impl Ssid {
    /// A hidden network announces no name, or only zeros.
    pub fn is_hidden(&self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }
}

impl From<&str> for Ssid {
    fn from(name: &str) -> Self {
        Self(name.as_bytes().to_vec())
    }
}

impl fmt::Display for Ssid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Anyone can put up a network, so its name must not change how the text around it reads.
        let turns_text = |c| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        let name = String::from_utf8_lossy(&self.0);
        f.write_str(&name.replace(|c: char| c.is_control() || turns_text(c), "\u{fffd}"))
    }
}

/// How a Wi-Fi network is protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Security {
    #[default]
    Open,
    /// Encrypted without a password.
    Owe,
    Wep,
    /// WPA or WPA2 with a password, which may offer WPA3 too.
    Psk,
    /// WPA3 with a password, and nothing older.
    Sae,
    Enterprise,
}

/// What a network asks for. A profile only fits a network that asks for the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum KeyKind {
    #[default]
    Open,
    Wep,
    Password,
    Enterprise,
}

impl Security {
    /// From an access point's `Flags`, `WpaFlags` and `RsnFlags`.
    pub fn from_flags(flags: u32, wpa: u32, rsn: u32) -> Self {
        const PRIVACY: u32 = 0x1;
        const PSK: u32 = 0x100;
        const ENTERPRISE: u32 = 0x200 | 0x2000;
        const SAE: u32 = 0x400;
        const OWE: u32 = 0x800;
        let keys = wpa | rsn;
        if keys & PSK != 0 {
            Self::Psk
        } else if keys & SAE != 0 {
            Self::Sae
        } else if keys & ENTERPRISE != 0 {
            Self::Enterprise
        } else if keys & OWE != 0 {
            Self::Owe
        } else if flags & PRIVACY != 0 && keys == 0 {
            Self::Wep
        } else {
            Self::Open
        }
    }

    pub fn key_kind(self) -> KeyKind {
        match self {
            Self::Open | Self::Owe => KeyKind::Open,
            Self::Wep => KeyKind::Wep,
            Self::Psk | Self::Sae => KeyKind::Password,
            Self::Enterprise => KeyKind::Enterprise,
        }
    }
}

impl KeyKind {
    /// From a profile's `key-mgmt`, or `None` when it has no Wi-Fi security at all.
    pub fn from_key_mgmt(key_mgmt: Option<&str>) -> Self {
        match key_mgmt {
            None | Some("owe") => Self::Open,
            Some("none") => Self::Wep,
            Some("wpa-psk" | "sae") => Self::Password,
            Some(_) => Self::Enterprise,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccessPoint {
    pub path: String,
    pub ssid: Ssid,
    pub bssid: String,
    /// In percent.
    pub strength: u8,
    pub security: Security,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Addresses {
    pub ip4: Vec<String>,
    pub ip6: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
}

impl Addresses {
    /// The IPv6 addresses worth showing. Every interface has a link-local one, which only helps
    /// when there is no other.
    pub fn useful_ip6(&self) -> Vec<&str> {
        let (local, wider): (Vec<&str>, Vec<&str>) = self
            .ip6
            .iter()
            .map(String::as_str)
            .partition(|address| is_link_local(address));
        if wider.is_empty() { local } else { wider }
    }
}

/// An address that only works on the same cable or Wi-Fi.
pub fn is_link_local(address: &str) -> bool {
    address
        .parse::<Ipv6Addr>()
        .is_ok_and(|address| address.is_unicast_link_local())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Device {
    pub path: String,
    pub interface: String,
    pub kind: DeviceKind,
    pub state: DeviceState,
    pub hw_address: String,
    /// What the hardware came with, when the current address was changed.
    pub permanent_hw_address: String,
    pub carrier: Option<bool>,
    pub speed_mbps: u32,
    /// The active connection on it.
    pub active: Option<String>,
    /// The profiles NetworkManager would activate on it right now.
    pub available: Vec<String>,
    pub access_points: Vec<AccessPoint>,
    pub active_access_point: Option<String>,
}

/// A saved connection profile. Its secrets are not part of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    pub path: String,
    pub uuid: String,
    pub name: String,
    pub kind: ProfileKind,
    /// The only interface it is for, if it names one.
    pub interface: Option<String>,
    /// The only hardware it is for, if it names one.
    pub mac_address: Option<String>,
    pub mac_denylist: Vec<String>,
    pub ssid: Option<Ssid>,
    pub bssid: Option<String>,
    pub key_kind: KeyKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Active {
    pub path: String,
    pub uuid: String,
    pub name: String,
    pub kind: ProfileKind,
    pub state: ActiveState,
    pub profile: String,
    pub devices: Vec<String>,
    /// Another program set it up, and NetworkManager only watches it.
    pub external: bool,
    pub addresses: Addresses,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Snapshot {
    /// NetworkManager is there to be asked.
    pub running: bool,
    pub wifi_enabled: bool,
    /// The radio is not blocked by a switch on the machine.
    pub wifi_hardware_enabled: bool,
    pub wwan_enabled: bool,
    /// Whether a Bluetooth adapter is on, when there is one.
    pub bluetooth_enabled: Option<bool>,
    pub connectivity: Connectivity,
    /// The page that NetworkManager looks for the internet with. A captive portal takes it over.
    pub check_page: Option<String>,
    /// The active connection that has the default route.
    pub primary: Option<String>,
    pub devices: Vec<Device>,
    pub active: Vec<Active>,
    pub profiles: Vec<Profile>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_break_out_of_its_line() {
        assert_eq!(Ssid::from("Corner Café").to_string(), "Corner Café");
        assert_eq!(
            Ssid::from("a\nb\u{202e}c").to_string(),
            "a\u{fffd}b\u{fffd}c"
        );
    }

    #[test]
    fn a_link_local_address_shows_only_without_another() {
        let with = |ip6: &[&str]| Addresses {
            ip6: ip6.iter().map(ToString::to_string).collect(),
            ..Addresses::default()
        };
        assert_eq!(
            with(&["fe80::1", "fd00::2", "2001:db8::3"]).useful_ip6(),
            ["fd00::2", "2001:db8::3"]
        );
        assert_eq!(with(&["fe80::1"]).useful_ip6(), ["fe80::1"]);
        assert!(with(&[]).useful_ip6().is_empty());
        assert!(is_link_local("febf::1") && !is_link_local("fec0::1"));
    }

    #[test]
    fn codes_become_names() {
        assert_eq!(Connectivity::from(2), Connectivity::Portal);
        assert_eq!(Connectivity::from(4), Connectivity::Full);
        assert_eq!(Connectivity::from(9), Connectivity::Unknown);
        assert_eq!(DeviceKind::from(1), DeviceKind::Ethernet);
        assert_eq!(DeviceKind::from(13), DeviceKind::Bridge);
        // A container's end of a virtual pair.
        assert_eq!(DeviceKind::from(20), DeviceKind::Other);
        assert_eq!(DeviceState::from(10), DeviceState::Unmanaged);
        assert_eq!(DeviceState::from(20), DeviceState::Unavailable);
        assert_eq!(DeviceState::from(60), DeviceState::Connecting);
        assert_eq!(DeviceState::from(100), DeviceState::Connected);
        assert_eq!(DeviceState::from(120), DeviceState::Failed);
        assert_eq!(ActiveState::from(2), ActiveState::Activated);
        assert_eq!(ProfileKind::from("wireguard"), ProfileKind::WireGuard);
        assert_eq!(ProfileKind::from("bridge"), ProfileKind::Other);
    }

    #[test]
    fn access_point_flags_say_how_it_is_protected() {
        assert_eq!(Security::from_flags(0, 0, 0), Security::Open);
        assert_eq!(Security::from_flags(1, 0, 0), Security::Wep);
        assert_eq!(Security::from_flags(1, 0, 0x188), Security::Psk);
        // WPA2 and WPA3 at once takes the older kind of profile, which can use both.
        assert_eq!(Security::from_flags(1, 0, 0x588), Security::Psk);
        assert_eq!(Security::from_flags(1, 0, 0x488), Security::Sae);
        assert_eq!(Security::from_flags(1, 0, 0x288), Security::Enterprise);
        assert_eq!(Security::from_flags(1, 0, 0x888), Security::Owe);
    }

    #[test]
    fn profiles_and_networks_name_the_same_kinds() {
        assert_eq!(KeyKind::from_key_mgmt(None), Security::Open.key_kind());
        assert_eq!(
            KeyKind::from_key_mgmt(Some("owe")),
            Security::Owe.key_kind()
        );
        assert_eq!(
            KeyKind::from_key_mgmt(Some("sae")),
            Security::Psk.key_kind()
        );
        assert_eq!(
            KeyKind::from_key_mgmt(Some("wpa-eap")),
            Security::Enterprise.key_kind()
        );
        assert_eq!(
            KeyKind::from_key_mgmt(Some("none")),
            Security::Wep.key_kind()
        );
    }

    #[test]
    fn names_show_even_when_they_are_not_text() {
        assert_eq!(Ssid::from("Café").to_string(), "Café");
        assert_eq!(Ssid(vec![b'a', 0xff]).to_string(), "a\u{fffd}");
        assert!(Ssid(vec![0, 0]).is_hidden() && Ssid::default().is_hidden());
        assert!(!Ssid::from("a").is_hidden());
    }
}
