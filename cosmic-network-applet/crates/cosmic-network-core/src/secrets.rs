//! What NetworkManager wants when it asks for secrets, and which of them may be kept.

use std::collections::BTreeMap;
use std::fmt;

/// Passwords by the name NetworkManager gives them. `Debug` shows only the names.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secrets(pub BTreeMap<String, String>);

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl Secrets {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<const N: usize> From<[(&str, &str); N]> for Secrets {
    fn from(secrets: [(&str, &str); N]) -> Self {
        Self(
            secrets
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect(),
        )
    }
}

/// One thing to type in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub label: String,
    /// Typed unseen.
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wanted {
    pub fields: Vec<Field>,
    /// What the VPN server says with its question.
    pub message: Option<String>,
}

/// `NMSettingSecretFlags`: a program of the user keeps it, rather than NetworkManager.
const AGENT_OWNED: u32 = 0x1;
/// `NMSettingSecretFlags`: ask for it every time.
const NOT_SAVED: u32 = 0x2;
/// `NMSettingSecretFlags`: it is not needed.
const NOT_REQUIRED: u32 = 0x4;

/// Whether the user's keyring is the place for a secret with these flags.
pub fn agent_keeps(flags: u32) -> bool {
    flags & AGENT_OWNED != 0 && flags & NOT_SAVED == 0
}

/// Whether a Wi-Fi network could take this password: 8 to 63 characters, or 64 hex digits.
pub fn is_wifi_password(password: &str) -> bool {
    match password.len() {
        8..=63 => true,
        64 => password.bytes().all(|byte| byte.is_ascii_hexdigit()),
        _ => false,
    }
}

fn label(key: &str) -> String {
    match key {
        "password" | "Xauth password" => "Password".to_owned(),
        "psk" | "wep-key0" => "Wi-Fi password".to_owned(),
        "private-key" => "Private key".to_owned(),
        "username" => "User name".to_owned(),
        "cert-pass" | "private-key-password" => "Private key password".to_owned(),
        "http-proxy-password" => "Proxy password".to_owned(),
        "http-proxy-username" => "Proxy user name".to_owned(),
        "IPSec secret" | "ipsec-psk" => "Group password".to_owned(),
        "challenge-response" => "Code".to_owned(),
        _ => key.to_owned(),
    }
}

fn field(key: &str, hidden: bool) -> Field {
    Field {
        key: key.to_owned(),
        label: label(key),
        hidden: hidden && !key.ends_with("username"),
    }
}

/// What to fill in, from NetworkManager's hints. A VPN asked about before it starts comes
/// without hints; then the flags in its settings name the secrets that it does not have.
pub fn wanted(setting: &str, hints: &[String], vpn_data: &BTreeMap<String, String>) -> Wanted {
    let mut wanted = Wanted::default();
    for hint in hints {
        if let Some(message) = hint.strip_prefix("x-vpn-message:") {
            wanted.message = Some(message.to_owned());
        } else if let Some(key) = hint.strip_prefix("x-dynamic-challenge-echo:") {
            wanted.fields.push(field(key, false));
        } else if let Some(key) = hint.strip_prefix("x-dynamic-challenge:") {
            wanted.fields.push(field(key, true));
        } else if !hint.contains(':') {
            wanted.fields.push(field(hint, true));
        }
    }
    if !wanted.fields.is_empty() {
        return wanted;
    }
    if setting == "vpn" {
        wanted
            .fields
            .extend(vpn_data.iter().filter_map(|(key, flags)| {
                let key = key.strip_suffix("-flags")?;
                let flags: u32 = flags.parse().ok()?;
                // A one-time code is only known once the server asks.
                (flags & (AGENT_OWNED | NOT_SAVED) != 0
                    && flags & NOT_REQUIRED == 0
                    && key != "challenge-response")
                    .then(|| field(key, true))
            }));
    }
    if wanted.fields.is_empty() {
        wanted.fields.push(match setting {
            "802-11-wireless-security" => field("psk", true),
            _ => field("password", true),
        });
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(wanted: &Wanted) -> Vec<(&str, bool)> {
        wanted
            .fields
            .iter()
            .map(|field| (field.key.as_str(), field.hidden))
            .collect()
    }

    fn hints(hints: &[&str]) -> Vec<String> {
        hints.iter().map(|hint| (*hint).to_owned()).collect()
    }

    #[test]
    fn hints_name_the_fields() {
        let asked = wanted(
            "vpn",
            &hints(&["username", "password", "x-vpn-message:Sign in to Lab"]),
            &BTreeMap::new(),
        );
        assert_eq!(keys(&asked), [("username", false), ("password", true)]);
        assert_eq!(asked.message.as_deref(), Some("Sign in to Lab"));
        assert_eq!(asked.fields[0].label, "User name");
    }

    #[test]
    fn a_one_time_code_is_asked_for_by_its_own_name() {
        let shown = wanted(
            "vpn",
            &hints(&["x-dynamic-challenge-echo:challenge-response"]),
            &BTreeMap::new(),
        );
        assert_eq!(keys(&shown), [("challenge-response", false)]);
        let unseen = wanted(
            "vpn",
            &hints(&["x-dynamic-challenge:challenge-response"]),
            &BTreeMap::new(),
        );
        assert_eq!(keys(&unseen), [("challenge-response", true)]);
        assert_eq!(unseen.fields[0].label, "Code");
    }

    #[test]
    fn without_hints_the_settings_say_what_is_missing() {
        let data = BTreeMap::from(
            [
                ("password-flags", "1"),
                ("cert-pass-flags", "2"),
                ("http-proxy-password-flags", "4"),
                ("other-flags", "0"),
                ("challenge-response-flags", "2"),
                ("remote", "vpn.example.com"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        assert_eq!(
            keys(&wanted("vpn", &[], &data)),
            [("cert-pass", true), ("password", true)]
        );
        assert_eq!(
            keys(&wanted("vpn", &[], &BTreeMap::new())),
            [("password", true)]
        );
        assert_eq!(
            keys(&wanted("802-11-wireless-security", &[], &BTreeMap::new())),
            [("psk", true)]
        );
        assert_eq!(
            keys(&wanted("802-1x", &[], &BTreeMap::new())),
            [("password", true)]
        );
    }

    #[test]
    fn only_what_the_user_wants_kept_goes_to_the_keyring() {
        assert!(agent_keeps(0x1));
        assert!(!agent_keeps(0x0) && !agent_keeps(0x2) && !agent_keeps(0x3));
    }

    #[test]
    fn wifi_passwords_have_a_length() {
        assert!(!is_wifi_password("1234567") && is_wifi_password("12345678"));
        assert!(is_wifi_password(&"a".repeat(63)) && is_wifi_password(&"a".repeat(64)));
        assert!(!is_wifi_password(&"x".repeat(64)) && !is_wifi_password(&"a".repeat(65)));
    }

    #[test]
    fn logs_never_show_a_secret() {
        let secrets = Secrets::from([("password", "hunter2")]);
        assert_eq!(format!("{secrets:?}"), r#"{"password"}"#);
        assert!(!secrets.is_empty());
    }
}
