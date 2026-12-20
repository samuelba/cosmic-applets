//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicContainerApplet`.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use cosmic_container_core::Engine;
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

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
    /// Show how many containers run beside the panel's icon.
    pub show_count: bool,
    /// Color the panel's icon when a container needs attention.
    pub panel_colors: bool,
    pub notify_crash: bool,
    pub notify_unhealthy: bool,
    /// Engines the user turned off.
    pub engines_off: Vec<Engine>,
    /// Containers and compose projects not to list, by name.
    pub hidden: Vec<String>,
    /// Containers and compose projects listed first, by name.
    pub pinned: Vec<String>,
    /// Fold the containers that do not run under their section.
    pub fold_stopped: bool,
    /// The terminal to open shells and logs in, as a program and the arguments before the
    /// command, e.g. `kitty` or `gnome-terminal --`. Empty for the one this computer has.
    pub terminal: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
            show_count: true,
            panel_colors: true,
            notify_crash: true,
            notify_unhealthy: true,
            engines_off: Vec::new(),
            hidden: Vec::new(),
            pinned: Vec::new(),
            fold_stopped: true,
            terminal: String::new(),
        }
    }
}

/// `names` with `name` in it, or without it.
pub fn toggled(names: &[String], name: &str, on: bool) -> Vec<String> {
    let mut names: Vec<String> = names.iter().filter(|n| *n != name).cloned().collect();
    if on {
        names.push(name.to_owned());
    }
    names.sort();
    names
}

impl Config {
    pub fn is_hidden(&self, name: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == name)
    }

    pub fn is_pinned(&self, name: &str) -> bool {
        self.pinned.iter().any(|pinned| pinned == name)
    }

    pub fn is_engine_on(&self, engine: Engine) -> bool {
        !self.engines_off.contains(&engine)
    }

    pub fn with_engine(&self, engine: Engine, on: bool) -> Vec<Engine> {
        let mut off: Vec<Engine> = self
            .engines_off
            .iter()
            .copied()
            .filter(|e| *e != engine)
            .collect();
        if !on {
            off.push(engine);
        }
        off.sort();
        off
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
    fn names_are_added_once_and_removed() {
        let names = toggled(&[], "web", true);
        let names = toggled(&names, "db", true);
        assert_eq!(toggled(&names, "web", true), ["db", "web"]);
        assert_eq!(toggled(&names, "web", false), ["db"]);
        let config = Config {
            hidden: names.clone(),
            pinned: vec!["db".into()],
            ..Config::default()
        };
        assert!(config.is_hidden("web") && !config.is_hidden("api"));
        assert!(config.is_pinned("db") && !config.is_pinned("web"));
    }

    #[test]
    fn engines_are_on_until_turned_off() {
        let config = Config::default();
        assert!(config.is_engine_on(Engine::Podman));
        let off = config.with_engine(Engine::Podman, false);
        assert_eq!(off, [Engine::Podman]);
        let config = Config {
            engines_off: off,
            ..config
        };
        assert!(!config.is_engine_on(Engine::Podman));
        assert!(config.with_engine(Engine::Podman, true).is_empty());
    }

    #[test]
    fn crashes_are_told_and_counted_by_default() {
        let config = Config::default();
        assert!(config.notify_crash && config.notify_unhealthy);
        assert!(config.show_count && config.panel_colors && config.fold_stopped);
        assert!(config.terminal.is_empty());
    }
}
