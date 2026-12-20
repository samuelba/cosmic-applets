//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicSyncthingApplet`.

use std::time::{SystemTime, UNIX_EPOCH};

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

/// One Syncthing instance to follow.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    /// Stays the same when the server is renamed; its API key is filed under it.
    pub id: String,
    pub name: String,
    /// The GUI address. Unused for the local server, whose config says where it listens.
    pub url: String,
    /// This user's own Syncthing: address and key come from its `config.xml`.
    pub local: bool,
    /// The SHA-256 of the certificate to trust instead of those the web trusts.
    pub cert_sha256: Option<String>,
    /// Folders not to list, by ID.
    pub hidden_folders: Vec<String>,
    pub enabled: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            local: false,
            cert_sha256: None,
            hidden_folders: Vec::new(),
            enabled: true,
        }
    }
}

impl ServerConfig {
    pub fn local() -> Self {
        Self {
            id: "local".to_owned(),
            name: "This computer".to_owned(),
            local: true,
            ..Self::default()
        }
    }

    pub fn is_hidden(&self, folder: &str) -> bool {
        self.hidden_folders.iter().any(|hidden| hidden == folder)
    }
}

/// An ID no other server has.
pub fn new_id(taken: &[ServerConfig]) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut candidate = nanos;
    loop {
        let id = format!("{candidate:x}");
        if !taken.iter().any(|server| server.id == id) {
            return id;
        }
        candidate += 1;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PanelMode {
    /// One icon for the worst state of all servers.
    #[default]
    Overall,
    /// One icon for each server.
    PerServer,
}

/// What follows the icon in a panel that lies, while something syncs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PanelExtra {
    #[default]
    Nothing,
    Percent,
    Rate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Config {
    /// Look for a new release every six hours.
    pub check_updates: bool,
    /// When the last look for a release was, in seconds since 1970.
    pub last_update_check: u64,
    /// The newest release a notification was shown for, so it is shown once.
    pub notified_version: String,
    pub servers: Vec<ServerConfig>,
    /// Whether this user's Syncthing was looked for on the first start.
    pub local_checked: bool,
    pub panel_mode: PanelMode,
    pub panel_extra: PanelExtra,
    /// Color the panel's icons by how the servers are.
    pub panel_colors: bool,
    /// List only the folders that sync, scan or have errors.
    pub only_attention: bool,
    pub notify_errors: bool,
    pub notify_pending: bool,
    pub notify_finished: bool,
    pub notify_offline: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
            servers: Vec::new(),
            local_checked: false,
            panel_mode: PanelMode::Overall,
            panel_extra: PanelExtra::Nothing,
            panel_colors: true,
            only_attention: false,
            notify_errors: true,
            notify_pending: true,
            notify_finished: false,
            notify_offline: false,
        }
    }
}

impl Config {
    pub fn server(&self, id: &str) -> Option<&ServerConfig> {
        self.servers.iter().find(|server| server.id == id)
    }

    /// The servers with `server` in place of the one with its ID, or added at the end.
    pub fn with_server(&self, server: ServerConfig) -> Vec<ServerConfig> {
        let mut servers = self.servers.clone();
        match servers.iter_mut().find(|known| known.id == server.id) {
            Some(known) => *known = server,
            None => servers.push(server),
        }
        servers
    }

    pub fn without_server(&self, id: &str) -> Vec<ServerConfig> {
        self.servers
            .iter()
            .filter(|server| server.id != id)
            .cloned()
            .collect()
    }

    /// The servers with `folder` hidden on `server`, or shown again.
    pub fn with_hidden(&self, server: &str, folder: &str, hidden: bool) -> Vec<ServerConfig> {
        let Some(known) = self.server(server) else {
            return self.servers.clone();
        };
        let mut changed = known.clone();
        changed.hidden_folders.retain(|id| id != folder);
        if hidden {
            changed.hidden_folders.push(folder.to_owned());
        }
        self.with_server(changed)
    }
}

/// The config and its handle, or the defaults when cosmic-config cannot be reached.
pub fn load(id: &str) -> (Option<cosmic_config::Config>, Config) {
    match cosmic_config::Config::new(id, VERSION) {
        Ok(handler) => {
            let config = Config::get_entry(&handler).unwrap_or_else(|(errors, config)| {
                for error in errors {
                    tracing::debug!(%error, "config entry");
                }
                config
            });
            (Some(handler), config)
        }
        Err(error) => {
            tracing::warn!(%error, "cannot open the applet's config");
            (None, Config::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(id: &str) -> ServerConfig {
        ServerConfig {
            id: id.to_owned(),
            name: id.to_uppercase(),
            url: format!("https://{id}:8384"),
            ..ServerConfig::default()
        }
    }

    #[test]
    fn servers_are_replaced_by_id_or_added() {
        let config = Config {
            servers: vec![ServerConfig::local(), remote("nas")],
            ..Config::default()
        };
        let renamed = ServerConfig {
            name: "Attic".into(),
            ..remote("nas")
        };
        let servers = config.with_server(renamed);
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[1].name, "Attic");
        assert_eq!(config.with_server(remote("vps")).len(), 3);
        assert_eq!(config.without_server("local"), [remote("nas")]);
    }

    #[test]
    fn folders_are_hidden_once_and_shown_again() {
        let config = Config {
            servers: vec![remote("nas")],
            ..Config::default()
        };
        let servers = config.with_hidden("nas", "photos", true);
        let config = Config { servers, ..config };
        assert!(config.server("nas").unwrap().is_hidden("photos"));
        let again = config.with_hidden("nas", "photos", true);
        assert_eq!(again[0].hidden_folders, ["photos"]);
        let shown = config.with_hidden("nas", "photos", false);
        assert!(shown[0].hidden_folders.is_empty());
        assert_eq!(config.with_hidden("nope", "photos", true), config.servers);
    }

    #[test]
    fn new_ids_are_free() {
        let taken = vec![remote("a")];
        let id = new_id(&taken);
        assert!(!id.is_empty() && id != "a");
    }

    #[test]
    fn errors_and_requests_are_told_by_default() {
        let config = Config::default();
        assert!(config.check_updates && config.notify_errors && config.notify_pending);
        assert!(!config.notify_finished && !config.notify_offline);
        assert_eq!(config.panel_mode, PanelMode::Overall);
        assert!(ServerConfig::local().local && ServerConfig::default().enabled);
    }
}
