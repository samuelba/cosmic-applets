//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicCheatsheetApplet`.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use cosmic_cheatsheet_core::Note;
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
pub struct Config {
    /// Look for a new release every six hours.
    pub check_updates: bool,
    /// When the last look for a release was, in seconds since 1970.
    pub last_update_check: u64,
    /// The newest release a notification was shown for, so it is shown once.
    pub notified_version: String,
    /// List the default bindings the user removed, struck through.
    pub show_disabled: bool,
    /// Categories not to list, by their key.
    pub hidden_categories: Vec<String>,
    /// Shortcuts of other applications, to keep on the sheet.
    pub notes: Vec<Note>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
            show_disabled: true,
            hidden_categories: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl Config {
    pub fn is_hidden(&self, key: &str) -> bool {
        self.hidden_categories.iter().any(|hidden| hidden == key)
    }

    /// The hidden categories with `key` hidden or shown.
    pub fn with_hidden(&self, key: &str, hidden: bool) -> Vec<String> {
        let mut keys: Vec<String> = self
            .hidden_categories
            .iter()
            .filter(|k| *k != key)
            .cloned()
            .collect();
        if hidden {
            keys.push(key.to_owned());
        }
        keys.sort();
        keys
    }

    /// The notes with the one at `index` replaced, or removed for `None`, or added at the end
    /// when `index` is past them.
    pub fn with_note(&self, index: usize, note: Option<Note>) -> Vec<Note> {
        let mut notes = self.notes.clone();
        match (index < notes.len(), note) {
            (true, Some(note)) => notes[index] = note,
            (true, None) => {
                notes.remove(index);
            }
            (false, Some(note)) => notes.push(note),
            (false, None) => {}
        }
        notes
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

    fn note(title: &str) -> Note {
        Note {
            app: "Firefox".into(),
            title: title.into(),
            keys: "Ctrl+T".into(),
        }
    }

    #[test]
    fn categories_are_hidden_once_and_shown_again() {
        let config = Config::default();
        let hidden = config.with_hidden("system", true);
        let config = Config {
            hidden_categories: hidden,
            ..config
        };
        assert!(config.is_hidden("system") && !config.is_hidden("custom"));
        assert_eq!(config.with_hidden("system", true), ["system"]);
        assert!(config.with_hidden("system", false).is_empty());
    }

    #[test]
    fn notes_are_added_changed_and_removed() {
        let config = Config::default();
        let notes = config.with_note(0, Some(note("New tab")));
        let config = Config { notes, ..config };
        assert_eq!(config.notes, [note("New tab")]);
        let notes = config.with_note(0, Some(note("Open tab")));
        assert_eq!(notes, [note("Open tab")]);
        let notes = config.with_note(5, Some(note("Close tab")));
        assert_eq!(notes.len(), 2);
        assert!(config.with_note(0, None).is_empty());
        assert_eq!(config.with_note(3, None), config.notes);
    }

    #[test]
    fn disabled_bindings_show_and_updates_are_looked_for_by_default() {
        let config = Config::default();
        assert!(config.show_disabled && config.check_updates);
        assert!(config.notes.is_empty() && config.hidden_categories.is_empty());
    }
}
