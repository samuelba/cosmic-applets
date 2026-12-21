#![allow(dead_code)]

use cosmic_cheatsheet_core::{Action, Binding, Entry, Note, Shortcuts, Source, SystemActions};

pub fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

pub fn defaults() -> Shortcuts {
    ron::from_str(&fixture("defaults.ron")).unwrap()
}

pub fn custom() -> Shortcuts {
    ron::from_str(&fixture("custom.ron")).unwrap()
}

pub fn system_actions() -> SystemActions {
    ron::from_str(&fixture("system_actions.ron")).unwrap()
}

pub fn notes() -> Vec<Note> {
    vec![
        Note {
            app: "VS Code".into(),
            title: "Command palette".into(),
            keys: "Ctrl+Shift+P, F1".into(),
        },
        Note {
            app: "VS Code".into(),
            title: "Keyboard shortcuts".into(),
            keys: "ctrl+k ctrl+s".into(),
        },
        Note {
            app: "Firefox".into(),
            title: "Reopen closed tab".into(),
            keys: "Control+Shift+T".into(),
        },
    ]
}

pub fn entries_of(defaults: &Shortcuts, custom: &Shortcuts) -> Vec<Entry> {
    cosmic_cheatsheet_core::entries(defaults, custom, &system_actions(), &notes())
}

pub fn entries() -> Vec<Entry> {
    entries_of(&defaults(), &custom())
}

pub fn keys(text: &str) -> Binding {
    text.parse().unwrap()
}

pub fn entry<'a>(entries: &'a [Entry], action: &Action) -> &'a Entry {
    entries
        .iter()
        .find(|entry| entry.source == Source::Shortcut(action.clone()))
        .unwrap_or_else(|| panic!("no entry for {action:?}"))
}

pub fn named<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("no entry named {name}"))
}

/// An entry's keys as text, the disabled ones marked with a leading `-`.
pub fn texts(entry: &Entry) -> Vec<String> {
    entry
        .keys
        .iter()
        .map(|keys| {
            if keys.disabled {
                format!("-{}", keys.text())
            } else {
                keys.text()
            }
        })
        .collect()
}
