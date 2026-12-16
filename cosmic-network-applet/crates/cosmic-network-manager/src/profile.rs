//! Connection profiles: reading the ones there are, and writing one for a new Wi-Fi network.

use std::collections::HashMap;
use std::fmt;

use cosmic_network_core::{KeyKind, Profile, ProfileKind, Security, Ssid};
use zbus::Variant;

use crate::bus::{Properties, Settings, get};

pub(crate) const WIFI: &str = "802-11-wireless";
pub(crate) const WIFI_SECURITY: &str = "802-11-wireless-security";
pub(crate) const ENTERPRISE: &str = "802-1x";

/// What it takes to get into a new network.
#[derive(Clone, PartialEq, Eq)]
pub enum Login {
    Open,
    Password(String),
    /// PEAP with a user name and a password.
    Enterprise {
        user: String,
        password: String,
        /// Refuse a server without a certificate that the system trusts.
        check_certificate: bool,
        /// The name the server's certificate must carry.
        server: Option<String>,
    },
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Open => "Open",
            Self::Password(_) => "Password(…)",
            Self::Enterprise { .. } => "Enterprise(…)",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNetwork {
    pub device: String,
    pub access_point: String,
    pub ssid: Ssid,
    pub security: Security,
    pub login: Login,
}

fn mac(bytes: &[u8]) -> Option<String> {
    (!bytes.is_empty()).then(|| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    })
}

/// A profile from its settings. `None` without the settings that every profile has.
pub(crate) fn parse(path: &str, settings: &Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    let kind_name: String = get(connection, "type")?;
    let empty = Properties::new();
    let hardware = settings.get(&kind_name).unwrap_or(&empty);
    let bytes = |key| get::<Vec<u8>>(hardware, key);
    Some(Profile {
        path: path.to_owned(),
        uuid: get(connection, "uuid")?,
        name: get(connection, "id").unwrap_or_default(),
        kind: ProfileKind::from(kind_name.as_str()),
        interface: get(connection, "interface-name").filter(|name: &String| !name.is_empty()),
        mac_address: bytes("mac-address").and_then(|bytes| mac(&bytes)),
        mac_denylist: get(hardware, "mac-address-denylist")
            .or_else(|| get(hardware, "mac-address-blacklist"))
            .unwrap_or_default(),
        ssid: bytes("ssid").map(Ssid),
        bssid: bytes("bssid").and_then(|bytes| mac(&bytes)),
        key_kind: KeyKind::from_key_mgmt(
            settings
                .get(WIFI_SECURITY)
                .and_then(|security| get::<String>(security, "key-mgmt"))
                .as_deref(),
        ),
    })
}

impl NewNetwork {
    pub(crate) fn settings(&self) -> HashMap<&str, HashMap<&str, Variant<'_>>> {
        let mut settings = HashMap::from([
            (
                "connection",
                HashMap::from([
                    ("id", Variant::from(self.ssid.to_string())),
                    ("type", Variant::from(WIFI)),
                ]),
            ),
            (
                WIFI,
                HashMap::from([("ssid", Variant::from(self.ssid.0.clone()))]),
            ),
        ]);
        let key_mgmt = match (&self.login, self.security) {
            (Login::Open, Security::Owe) => Some("owe"),
            (Login::Open, _) => None,
            (Login::Password(_), Security::Sae) => Some("sae"),
            (Login::Password(_), _) => Some("wpa-psk"),
            (Login::Enterprise { .. }, _) => Some("wpa-eap"),
        };
        if let Some(key_mgmt) = key_mgmt {
            let mut security = HashMap::from([("key-mgmt", Variant::from(key_mgmt))]);
            if let Login::Password(password) = &self.login {
                security.insert("psk", Variant::from(password.as_str()));
            }
            settings.insert(WIFI_SECURITY, security);
        }
        if let Login::Enterprise {
            user,
            password,
            check_certificate,
            server,
        } = &self.login
        {
            let mut enterprise = HashMap::from([
                ("eap", Variant::from(vec!["peap"])),
                ("phase2-auth", Variant::from("mschapv2")),
                ("identity", Variant::from(user.as_str())),
                ("password", Variant::from(password.as_str())),
                ("system-ca-certs", Variant::from(*check_certificate)),
            ]);
            if let Some(server) = server.as_deref().filter(|_| *check_certificate) {
                enterprise.insert("domain-suffix-match", Variant::from(server));
            }
            settings.insert(ENTERPRISE, enterprise);
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use zbus::OwnedVariant;

    use super::*;

    fn owned(value: Variant<'_>) -> OwnedVariant {
        value.try_into_owned().unwrap()
    }

    fn settings(groups: Vec<(&str, Vec<(&str, Variant<'_>)>)>) -> Settings {
        groups
            .into_iter()
            .map(|(group, values)| {
                let values = values
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), owned(value)))
                    .collect();
                (group.to_owned(), values)
            })
            .collect()
    }

    #[test]
    fn a_wired_profile_keeps_what_binds_it() {
        let parsed = parse(
            "/1",
            &settings(vec![
                (
                    "connection",
                    vec![
                        ("id", "Camera".into()),
                        ("uuid", "u1".into()),
                        ("type", "802-3-ethernet".into()),
                        ("interface-name", "eth1".into()),
                    ],
                ),
                (
                    "802-3-ethernet",
                    vec![
                        (
                            "mac-address",
                            vec![0xaa_u8, 0xbb, 0xcc, 0xdd, 0xee, 1].into(),
                        ),
                        (
                            "mac-address-blacklist",
                            vec!["AA:00:00:00:00:01".to_owned()].into(),
                        ),
                    ],
                ),
            ]),
        )
        .unwrap();
        assert_eq!(parsed.kind, ProfileKind::Ethernet);
        assert_eq!(parsed.interface.as_deref(), Some("eth1"));
        assert_eq!(parsed.mac_address.as_deref(), Some("AA:BB:CC:DD:EE:01"));
        assert_eq!(parsed.mac_denylist, ["AA:00:00:00:00:01"]);
        assert_eq!((parsed.ssid, parsed.bssid), (None, None));
    }

    #[test]
    fn a_wifi_profile_keeps_its_network_and_kind_of_key() {
        let parsed = parse(
            "/2",
            &settings(vec![
                (
                    "connection",
                    vec![
                        ("id", "Lab static".into()),
                        ("uuid", "u2".into()),
                        ("type", WIFI.into()),
                    ],
                ),
                (WIFI, vec![("ssid", b"Lab".to_vec().into())]),
                (WIFI_SECURITY, vec![("key-mgmt", "sae".into())]),
            ]),
        )
        .unwrap();
        assert_eq!(parsed.ssid, Some(Ssid::from("Lab")));
        assert_eq!(parsed.key_kind, KeyKind::Password);
        assert_eq!(parsed.mac_address, None);
    }

    #[test]
    fn a_profile_without_its_basics_is_left_out() {
        assert_eq!(parse("/3", &Settings::new()), None);
        assert_eq!(
            parse(
                "/3",
                &settings(vec![("connection", vec![("id", "x".into())])])
            ),
            None
        );
    }

    fn network(security: Security, login: Login) -> NewNetwork {
        NewNetwork {
            device: "/d".into(),
            access_point: "/ap".into(),
            ssid: Ssid::from("Cafe"),
            security,
            login,
        }
    }

    #[test]
    fn a_new_network_gets_the_settings_for_its_security() {
        let key_mgmt = |security, login| {
            network(security, login)
                .settings()
                .get(WIFI_SECURITY)
                .map(|values| values["key-mgmt"].to_string())
        };
        let password = || Login::Password("hunter2hunter2".into());
        assert_eq!(key_mgmt(Security::Open, Login::Open), None);
        assert_eq!(
            key_mgmt(Security::Owe, Login::Open).as_deref(),
            Some("\"owe\"")
        );
        assert_eq!(
            key_mgmt(Security::Psk, password()).as_deref(),
            Some("\"wpa-psk\"")
        );
        assert_eq!(
            key_mgmt(Security::Sae, password()).as_deref(),
            Some("\"sae\"")
        );
    }

    #[test]
    fn an_enterprise_login_checks_the_server_unless_told_not_to() {
        let login = |check_certificate| Login::Enterprise {
            user: "sam".into(),
            password: "hunter2".into(),
            check_certificate,
            server: Some("radius.example.com".into()),
        };
        let checked = network(Security::Enterprise, login(true));
        let checked = &checked.settings()[ENTERPRISE];
        assert_eq!(checked["system-ca-certs"], Variant::from(true));
        assert_eq!(
            checked["domain-suffix-match"],
            Variant::from("radius.example.com")
        );
        let unchecked = network(Security::Enterprise, login(false));
        let unchecked = &unchecked.settings()[ENTERPRISE];
        assert_eq!(unchecked["system-ca-certs"], Variant::from(false));
        assert!(!unchecked.contains_key("domain-suffix-match"));
        assert!(!format!("{:?}", login(true)).contains("hunter2"));
        assert!(!format!("{:?}", Login::Password("hunter2".into())).contains("hunter2"));
    }
}
