//! How the toggles without a check were last switched, by item ID, under the state folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `~/.local/state/cosmic-command-applet/toggles.json`.
pub fn default_path() -> Option<PathBuf> {
    crate::history::default_path().map(|path| path.with_file_name("toggles.json"))
}

pub fn load(path: &Path) -> BTreeMap<String, bool> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, states: &BTreeMap<String, bool>) -> Result<(), crate::FileError> {
    let text = serde_json::to_string_pretty(states).unwrap_or_else(|_| "{}".to_owned());
    crate::file::write(path, &text)?;
    let _ = std::fs::remove_file(path.with_extension("json.bak"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("toggles.json");
        assert!(load(&path).is_empty());
        let states = BTreeMap::from([("vpn".to_owned(), true)]);
        save(&path, &states).unwrap();
        save(&path, &states).unwrap();
        assert_eq!(load(&path), states);
        assert!(!dir.path().join("toggles.json.bak").exists());
        std::fs::write(&path, "garbage").unwrap();
        assert!(load(&path).is_empty());
        assert!(
            default_path()
                .unwrap()
                .ends_with("cosmic-command-applet/toggles.json")
        );
    }
}
