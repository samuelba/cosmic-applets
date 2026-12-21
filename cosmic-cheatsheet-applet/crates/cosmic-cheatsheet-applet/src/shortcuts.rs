//! COSMIC's shortcut config: read, watched for changes, and written where the user's own
//! bindings go. Settings and cosmic-comp read the same file, so a change shows up in both.

use cosmic::cosmic_config::{
    self, ConfigGet, ConfigSet, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry,
};
use cosmic_cheatsheet_core::{Shortcuts, SystemActions};
use cosmic_settings_config::shortcuts as settings;
use serde::{Deserialize, Serialize};

pub const ID: &str = settings::ID;
const VERSION: u64 = 1;

/// The keys of the shortcut config the cheat sheet reads, to watch them with libcosmic's own
/// cosmic-config.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
pub struct Watched {
    pub defaults: Shortcuts,
    pub custom: Shortcuts,
}

/// What the sheet is made of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    pub defaults: Shortcuts,
    pub custom: Shortcuts,
    pub system_actions: SystemActions,
}

pub fn handle() -> Option<cosmic_config::Config> {
    cosmic_config::Config::new(ID, VERSION)
        .inspect_err(|error| tracing::warn!(%error, "cannot open the shortcut config"))
        .ok()
}

fn read(handle: &cosmic_config::Config, key: &str) -> Shortcuts {
    match handle.get::<Shortcuts>(key) {
        Ok(shortcuts) => shortcuts,
        Err(cosmic_config::Error::NotFound) => Shortcuts::default(),
        Err(error) => {
            tracing::warn!(%error, key, "cannot read the shortcuts");
            Shortcuts::default()
        }
    }
}

/// The commands of the system actions, as Settings reads them: the system's with the user's
/// over them.
pub fn system_actions() -> SystemActions {
    settings::context()
        .map(|context| settings::system_actions(&context))
        .unwrap_or_default()
}

pub fn load(handle: Option<&cosmic_config::Config>) -> Loaded {
    let Some(handle) = handle else {
        return Loaded::default();
    };
    Loaded {
        defaults: read(handle, "defaults"),
        custom: read(handle, "custom"),
        system_actions: system_actions(),
    }
}

/// Writes the user's bindings; cosmic-comp applies them as the file changes.
pub fn save(handle: Option<&cosmic_config::Config>, custom: &Shortcuts) -> Result<(), String> {
    let handle = handle.ok_or("The shortcut config cannot be opened.")?;
    handle
        .set("custom", custom)
        .map_err(|error| format!("The shortcuts cannot be saved: {error}"))
}
