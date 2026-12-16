//! What the user types: the login for a new network, and the answers to NetworkManager.

use std::collections::BTreeMap;
use std::fmt;

use cosmic_network_core::{KeyKind, Network, Overview, Secrets, is_wifi_password};
use cosmic_network_manager::{Login, NewNetwork, Prompt};

/// Typed text that stays out of logs.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Typed(pub String);

impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("…")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinField {
    User,
    Password,
    Server,
}

/// The login for a network without a profile.
#[derive(Debug, Clone)]
pub struct JoinForm {
    pub device: String,
    pub network: Network,
    pub user: Typed,
    pub password: Typed,
    /// The name that the server's certificate has to carry. May stay empty.
    pub server: Typed,
    pub check_certificate: bool,
    pub shown: bool,
    pub working: bool,
    pub error: Option<String>,
}

impl JoinForm {
    pub fn new(device: String, network: Network) -> Self {
        Self {
            device,
            network,
            user: Typed::default(),
            password: Typed::default(),
            server: Typed::default(),
            check_certificate: true,
            shown: false,
            working: false,
            error: None,
        }
    }

    pub fn is_for(&self, device: &str, network: &Network) -> bool {
        self.device == device
            && self.network.ssid == network.ssid
            && self.network.security.key_kind() == network.security.key_kind()
    }

    /// Access points come and go while the user types.
    pub fn follow(&mut self, overview: &Overview) {
        let network = overview
            .interface(&self.device)
            .and_then(|interface| {
                interface
                    .networks
                    .iter()
                    .find(|network| self.is_for(&self.device, network))
            })
            .cloned();
        if let Some(network) = network {
            self.network = network;
        }
    }

    pub fn is_enterprise(&self) -> bool {
        self.network.security.key_kind() == KeyKind::Enterprise
    }

    pub fn set(&mut self, field: JoinField, value: Typed) {
        self.error = None;
        match field {
            JoinField::User => self.user = value,
            JoinField::Password => self.password = value,
            JoinField::Server => self.server = value,
        }
    }

    /// The name is matched from its end, so a lone `com` would let in anyone.
    pub fn server_fits(&self) -> bool {
        let server = self.server.0.trim();
        server.is_empty() || server.trim_matches('.').contains('.')
    }

    fn login(&self) -> Option<Login> {
        match self.network.security.key_kind() {
            KeyKind::Open => Some(Login::Open),
            KeyKind::Password => {
                is_wifi_password(&self.password.0).then(|| Login::Password(self.password.0.clone()))
            }
            KeyKind::Enterprise => {
                let (user, server) = (self.user.0.trim(), self.server.0.trim());
                let checks = !self.check_certificate || self.server_fits();
                (!user.is_empty() && !self.password.0.is_empty() && checks).then(|| {
                    Login::Enterprise {
                        user: user.to_owned(),
                        password: self.password.0.clone(),
                        check_certificate: self.check_certificate,
                        server: (!server.is_empty()).then(|| server.to_owned()),
                    }
                })
            }
            KeyKind::Wep => None,
        }
    }

    /// The network with its login, once everything needed is typed.
    pub fn ready(&self) -> Option<NewNetwork> {
        if self.working {
            return None;
        }
        Some(NewNetwork {
            device: self.device.clone(),
            access_point: self.network.access_point.clone(),
            ssid: self.network.ssid.clone(),
            security: self.network.security,
            login: self.login()?,
        })
    }
}

/// A question from NetworkManager with what is typed so far.
#[derive(Debug, Clone)]
pub struct PromptForm {
    pub prompt: Prompt,
    pub values: BTreeMap<String, Typed>,
    pub shown: bool,
}

impl PromptForm {
    pub fn new(prompt: Prompt) -> Self {
        let user = prompt.user.clone().unwrap_or_default();
        let values = prompt
            .wanted
            .fields
            .iter()
            .map(|field| {
                let value = if field.key == "username" {
                    Typed(user.clone())
                } else {
                    Typed::default()
                };
                (field.key.clone(), value)
            })
            .collect();
        Self {
            prompt,
            values,
            shown: false,
        }
    }

    pub fn value(&self, key: &str) -> &str {
        self.values.get(key).map_or("", |value| &value.0)
    }

    /// The answer, once no field is empty.
    pub fn ready(&self) -> Option<Secrets> {
        self.values
            .values()
            .all(|value| !value.0.is_empty())
            .then(|| {
                Secrets(
                    self.values
                        .iter()
                        .map(|(key, value)| (key.clone(), value.0.clone()))
                        .collect(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use cosmic_network_core::{Field, Security, Ssid, Wanted};

    use super::*;

    fn network(security: Security) -> Network {
        Network {
            ssid: Ssid::from("Cafe"),
            security,
            access_point: "/ap".into(),
            strength: 50,
            active: false,
            saved: Vec::new(),
        }
    }

    fn typed(text: &str) -> Typed {
        Typed(text.to_owned())
    }

    #[test]
    fn a_password_has_to_be_long_enough() {
        let mut form = JoinForm::new("/d".into(), network(Security::Psk));
        form.set(JoinField::Password, typed("short"));
        assert_eq!(form.ready(), None);
        form.set(JoinField::Password, typed("long enough"));
        assert_eq!(
            form.ready().unwrap().login,
            Login::Password("long enough".into())
        );
        form.working = true;
        assert_eq!(form.ready(), None);
    }

    #[test]
    fn an_enterprise_login_needs_a_user_and_checks_the_server() {
        let mut form = JoinForm::new("/d".into(), network(Security::Enterprise));
        assert!(form.is_enterprise());
        form.set(JoinField::Password, typed("x"));
        assert_eq!(form.ready(), None);
        form.set(JoinField::User, typed(" sam "));
        form.set(JoinField::Server, typed(" "));
        assert_eq!(
            form.ready().unwrap().login,
            Login::Enterprise {
                user: "sam".into(),
                password: "x".into(),
                check_certificate: true,
                server: None
            }
        );
    }

    #[test]
    fn a_server_name_has_to_name_a_server() {
        let mut form = JoinForm::new("/d".into(), network(Security::Enterprise));
        form.set(JoinField::User, typed("sam"));
        form.set(JoinField::Password, typed("x"));
        // It is matched from its end, so this would let in half the internet.
        form.set(JoinField::Server, typed("com"));
        assert_eq!(form.ready(), None);
        form.check_certificate = false;
        assert!(form.ready().is_some());
        form.check_certificate = true;
        form.set(JoinField::Server, typed("radius.example.com"));
        assert!(form.ready().is_some());
    }

    #[test]
    fn open_networks_need_nothing_and_wep_is_left_to_the_settings() {
        let ready = |security| JoinForm::new("/d".into(), network(security)).ready();
        assert_eq!(ready(Security::Open).unwrap().login, Login::Open);
        assert_eq!(ready(Security::Wep), None);
    }

    #[test]
    fn a_form_belongs_to_one_network() {
        let form = JoinForm::new("/d".into(), network(Security::Psk));
        assert!(form.is_for("/d", &network(Security::Sae)));
        assert!(!form.is_for("/d", &network(Security::Open)));
        assert!(!form.is_for("/other", &network(Security::Psk)));
    }

    #[test]
    fn a_question_is_answered_when_every_field_is_filled() {
        let field = |key: &str| Field {
            key: key.into(),
            label: key.into(),
            hidden: true,
        };
        let mut form = PromptForm::new(Prompt {
            id: 1,
            profile: "/p".into(),
            uuid: "u".into(),
            name: "Work".into(),
            wanted: Wanted {
                fields: vec![field("username"), field("password")],
                message: None,
            },
            user: Some("sam".into()),
            rejected: false,
        });
        assert_eq!(form.value("username"), "sam");
        assert_eq!(form.ready(), None);
        form.values.insert("password".into(), typed("hunter2"));
        assert_eq!(
            form.ready(),
            Some(Secrets::from([
                ("password", "hunter2"),
                ("username", "sam")
            ]))
        );
        assert!(!format!("{form:?}").contains("hunter2"));
    }
}
