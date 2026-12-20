//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicVpnApplet`.

use std::path::PathBuf;

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use cosmic_vpn_core::VpnKind;
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
pub struct Config {
    pub show_tailscale: bool,
    pub show_netbird: bool,
    /// Look for a new release every six hours.
    pub check_updates: bool,
    /// Where Taildrop saves files; empty means the Downloads folder.
    pub taildrop_dir: String,
    /// When the last look for a release was, in seconds since 1970.
    pub last_update_check: u64,
    /// The newest release a notification was shown for, so it is shown once.
    pub notified_version: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            show_tailscale: true,
            show_netbird: true,
            check_updates: true,
            taildrop_dir: String::new(),
            last_update_check: 0,
            notified_version: String::new(),
        }
    }
}

impl Config {
    pub fn shows(&self, kind: VpnKind) -> bool {
        match kind {
            VpnKind::Tailscale => self.show_tailscale,
            VpnKind::NetBird => self.show_netbird,
        }
    }

    pub fn taildrop_dir(&self) -> PathBuf {
        if !self.taildrop_dir.is_empty() {
            return PathBuf::from(&self.taildrop_dir);
        }
        directories::UserDirs::new()
            .and_then(|dirs| dirs.download_dir().map(PathBuf::from))
            .or_else(|| directories::BaseDirs::new().map(|dirs| dirs.home_dir().join("Downloads")))
            .unwrap_or_else(|| PathBuf::from("Downloads"))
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

    #[test]
    fn defaults_show_everything_and_check_for_updates() {
        let config = Config::default();
        assert!(config.shows(VpnKind::Tailscale) && config.shows(VpnKind::NetBird));
        assert!(config.check_updates);
        assert!(
            config.taildrop_dir().is_absolute()
                || config.taildrop_dir() == std::path::Path::new("Downloads")
        );
        let custom = Config {
            taildrop_dir: "/tmp/in".into(),
            show_netbird: false,
            ..Config::default()
        };
        assert_eq!(custom.taildrop_dir(), PathBuf::from("/tmp/in"));
        assert!(!custom.shows(VpnKind::NetBird));
    }
}
