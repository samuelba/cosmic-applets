//! The servers' API keys in the keyring, filed under the applet's ID and the server's.

use std::collections::HashMap;
use std::fmt;

use cosmic_applet_secrets::Keyring;

use crate::app::APP_ID;

fn attributes(server: &str) -> [(&str, &str); 2] {
    [("xdg:schema", APP_ID), ("server", server)]
}

/// API keys by server ID, which stay out of logs.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keys(pub HashMap<String, String>);

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

/// The keys found, by server ID. A server without one is left out.
pub(crate) async fn load(servers: Vec<String>) -> Keys {
    let keyring = Keyring::session().await;
    let mut keys = HashMap::new();
    for server in servers {
        match keyring.find(&attributes(&server)).await {
            Ok(Some(key)) => {
                keys.insert(server, key);
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, server, "no API key from the keyring"),
        }
    }
    Keys(keys)
}

pub(crate) async fn save(server: String, name: String, key: String) -> Result<(), String> {
    Keyring::session()
        .await
        .store(
            &format!("Syncthing API key for {name}"),
            &attributes(&server),
            &key,
        )
        .await
        .map_err(|error| error.to_string())
}

pub(crate) async fn forget(server: String) {
    if let Err(error) = Keyring::session().await.delete(&attributes(&server)).await {
        tracing::warn!(%error, server, "the API key stays in the keyring");
    }
}
