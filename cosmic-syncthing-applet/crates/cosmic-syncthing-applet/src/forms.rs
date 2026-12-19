//! The form that adds or changes a server.

use std::fmt;

use cosmic_syncthing_client::Endpoint;

use crate::config::{ServerConfig, new_id};

/// Typed text that stays out of logs.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Typed(pub String);

impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("…")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Url,
    Key,
}

#[derive(Debug, Clone, Default)]
pub struct ServerForm {
    /// The server being changed, or `None` for a new one.
    pub editing: Option<ServerConfig>,
    pub name: String,
    pub url: String,
    /// Empty keeps the key the server has.
    pub key: Typed,
    pub key_shown: bool,
    /// The certificate the user chose to trust.
    pub pin: Option<String>,
    /// A certificate the server showed that nobody trusts yet.
    pub offered: Option<String>,
    pub checking: bool,
    pub error: Option<String>,
    /// The last check failed in a way that saving anyway makes sense.
    pub can_save_anyway: bool,
}

/// What a filled-in form gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
    pub server: ServerConfig,
    pub endpoint: Option<Endpoint>,
    /// A new key to keep, if one was typed.
    pub key: Option<String>,
}

impl ServerForm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn edit(server: &ServerConfig) -> Self {
        Self {
            editing: Some(server.clone()),
            name: server.name.clone(),
            url: server.url.clone(),
            pin: server.cert_sha256.clone(),
            ..Self::default()
        }
    }

    pub fn is_local(&self) -> bool {
        self.editing.as_ref().is_some_and(|server| server.local)
    }

    pub fn set(&mut self, field: Field, value: String) {
        match field {
            Field::Name => self.name = value,
            Field::Url => {
                if value.trim() != self.url.trim() {
                    self.pin = None;
                    self.offered = None;
                }
                self.url = value;
            }
            Field::Key => self.key = Typed(value),
        }
        self.error = None;
        self.can_save_anyway = false;
    }

    /// The server as typed, or why it cannot be one. `has_key` says whether the server being
    /// changed already has a key.
    pub fn filled(&self, taken: &[ServerConfig], has_key: bool) -> Result<Filled, String> {
        let base = self.editing.clone().unwrap_or_else(|| ServerConfig {
            id: new_id(taken),
            ..ServerConfig::default()
        });
        let key = Some(self.key.0.trim().to_owned()).filter(|key| !key.is_empty());
        if base.local {
            let name = self.name.trim();
            return Ok(Filled {
                server: ServerConfig {
                    name: if name.is_empty() {
                        base.name.clone()
                    } else {
                        name.to_owned()
                    },
                    ..base
                },
                endpoint: None,
                key: None,
            });
        }
        let endpoint = Endpoint::parse(&self.url)?;
        if key.is_none() && !has_key {
            return Err("Type the server's API key.".to_owned());
        }
        let name = match self.name.trim() {
            "" => endpoint.host.clone(),
            name => name.to_owned(),
        };
        Ok(Filled {
            server: ServerConfig {
                name,
                url: self.url.trim().to_owned(),
                cert_sha256: self.pin.clone().filter(|_| endpoint.tls),
                ..base
            },
            endpoint: Some(endpoint),
            key,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(form: &mut ServerForm, url: &str, key: &str) {
        form.set(Field::Url, url.to_owned());
        form.set(Field::Key, key.to_owned());
    }

    #[test]
    fn a_new_server_needs_an_address_and_a_key() {
        let mut form = ServerForm::new();
        assert!(form.filled(&[], false).is_err());
        typed(&mut form, "https://nas.lan:8384", "");
        assert_eq!(
            form.filled(&[], false).unwrap_err(),
            "Type the server's API key."
        );
        typed(&mut form, "https://nas.lan:8384", " key ");
        let filled = form.filled(&[], false).unwrap();
        assert_eq!(filled.server.name, "nas.lan");
        assert_eq!(filled.key.as_deref(), Some("key"));
        assert!(!filled.server.id.is_empty() && filled.server.enabled);
    }

    #[test]
    fn a_changed_server_keeps_its_key_and_id() {
        let known = ServerConfig {
            id: "nas".into(),
            name: "Attic".into(),
            url: "https://nas.lan:8384".into(),
            cert_sha256: Some("AB:CD".into()),
            hidden_folders: vec!["x".into()],
            ..ServerConfig::default()
        };
        let mut form = ServerForm::edit(&known);
        form.set(Field::Name, "Loft".into());
        let filled = form.filled(std::slice::from_ref(&known), true).unwrap();
        assert_eq!(filled.key, None);
        assert_eq!(filled.server.id, "nas");
        assert_eq!(filled.server.name, "Loft");
        assert_eq!(filled.server.cert_sha256.as_deref(), Some("AB:CD"));
        assert_eq!(filled.server.hidden_folders, ["x"]);
    }

    #[test]
    fn a_new_address_forgets_the_trusted_certificate() {
        let mut form = ServerForm::new();
        typed(&mut form, "https://a:8384", "key");
        form.pin = Some("AB".into());
        form.set(Field::Url, "https://a:8384 ".into());
        assert_eq!(form.pin.as_deref(), Some("AB"));
        form.set(Field::Url, "https://b:8384".into());
        assert_eq!(form.pin, None);
        form.pin = Some("AB".into());
        form.set(Field::Url, "http://b:8384".into());
        form.pin = Some("AB".into());
        assert_eq!(form.filled(&[], false).unwrap().server.cert_sha256, None);
    }

    #[test]
    fn the_local_server_only_changes_its_name() {
        let mut form = ServerForm::edit(&ServerConfig::local());
        assert!(form.is_local());
        form.set(Field::Name, "  ".into());
        let filled = form.filled(&[], false).unwrap();
        assert_eq!(filled.server, ServerConfig::local());
        assert_eq!(filled.endpoint, None);
        assert!(format!("{:?}", Typed("secret".into())) == "…");
    }
}
