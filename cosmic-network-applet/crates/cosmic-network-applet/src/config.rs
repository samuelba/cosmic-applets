//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicNetworkApplet`.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use cosmic_network_core::Radios;
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
pub struct Config {
    /// Look for a new release once a day.
    pub check_updates: bool,
    /// When the last look for a release was, in seconds since 1970.
    pub last_update_check: u64,
    /// The newest release a notification was shown for, so it is shown once.
    pub notified_version: String,
    /// The radios that airplane mode turned off, by name, to turn them on again.
    pub radios_before_airplane: Vec<String>,
    /// Show the Wi-Fi network's name after its icon in the panel.
    pub show_wifi_name: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
            radios_before_airplane: Vec::new(),
            show_wifi_name: false,
        }
    }
}

/// The names of the radios that are on.
pub fn names(radios: Radios) -> Vec<String> {
    let on = radios.on();
    [
        ("wifi", on.wifi),
        ("wwan", on.wwan),
        ("bluetooth", on.bluetooth),
    ]
    .into_iter()
    .filter(|(_, on)| on.is_some())
    .map(|(name, _)| name.to_owned())
    .collect()
}

impl Config {
    /// What leaving airplane mode turns on: what was on before, or else Wi-Fi.
    pub fn radios_after_airplane(&self) -> Radios {
        let was_on = |name: &str| {
            self.radios_before_airplane
                .iter()
                .any(|before| before == name)
                .then_some(true)
        };
        let radios = Radios {
            wifi: was_on("wifi"),
            wwan: was_on("wwan"),
            bluetooth: was_on("bluetooth"),
        };
        if radios == Radios::default() {
            Radios {
                wifi: Some(true),
                ..radios
            }
        } else {
            radios
        }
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
    fn airplane_mode_gives_back_what_it_took() {
        let before = Radios {
            wifi: Some(false),
            wwan: None,
            bluetooth: Some(true),
        };
        let config = Config {
            radios_before_airplane: names(before),
            ..Config::default()
        };
        assert_eq!(config.radios_before_airplane, ["bluetooth"]);
        assert_eq!(
            config.radios_after_airplane(),
            Radios {
                bluetooth: Some(true),
                ..Radios::default()
            }
        );
    }

    #[test]
    fn without_a_memory_wifi_comes_back() {
        assert_eq!(Config::default().radios_after_airplane().wifi, Some(true));
        assert!(Config::default().check_updates);
        assert!(!Config::default().show_wifi_name);
    }
}
