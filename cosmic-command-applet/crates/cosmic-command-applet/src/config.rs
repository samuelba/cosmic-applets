//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicCommandApplet`. The
//! menu itself is a file of its own, which people edit by hand too.

use std::path::PathBuf;

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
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
    /// The panel's icon: a name of the icon theme, or empty for the applet's own.
    pub panel_icon: String,
    /// Text beside the panel's icon.
    pub panel_text: String,
    /// A command whose first line of output stands beside the panel's icon, in place of the text.
    pub panel_command: String,
    /// How often the panel's command runs, in seconds.
    pub panel_every: u64,
    /// Color the panel's icon when a command failed while the menu was closed.
    pub panel_colors: bool,
    /// Notify when a command works, too, not only when it fails.
    pub notify_success: bool,
    /// The terminal commands run in, as a program and the arguments before the command, e.g.
    /// `kitty` or `gnome-terminal --`. Empty for the one this computer has.
    pub terminal: String,
    /// The shell commands run with, and the arguments before the command. Empty for `/bin/sh -c`.
    pub shell: String,
    /// The menu's file. Empty for `~/.config/cosmic-command-applet/menu.toml`.
    pub menu_file: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
            panel_icon: String::new(),
            panel_text: String::new(),
            panel_command: String::new(),
            panel_every: 30,
            panel_colors: true,
            notify_success: false,
            terminal: String::new(),
            shell: String::new(),
            menu_file: String::new(),
        }
    }
}

impl Config {
    /// The menu's file, as the setting names it or where it is by default.
    pub fn menu_path(&self) -> Option<PathBuf> {
        let named = self.menu_file.trim();
        if named.is_empty() {
            cosmic_command_core::file::default_path()
        } else {
            Some(cosmic_command_core::menu::expand_home(named))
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
    fn the_menu_is_in_the_config_folder_unless_named() {
        let config = Config::default();
        assert!(
            config
                .menu_path()
                .unwrap()
                .ends_with("cosmic-command-applet/menu.toml")
        );
        let named = Config {
            menu_file: "/tmp/menu.toml".into(),
            ..Config::default()
        };
        assert_eq!(named.menu_path().unwrap(), PathBuf::from("/tmp/menu.toml"));
        assert!(config.panel_colors && !config.notify_success && config.check_updates);
    }
}
