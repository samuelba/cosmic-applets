//! The cheat sheet's entries: one per action, with every binding it has and had by default, plus
//! the user's own notes.

use std::collections::BTreeSet;

use cosmic_settings_config::shortcuts::{Action, Binding, Shortcuts, SystemActions};
use serde::{Deserialize, Serialize};

use crate::names::{self, Category};

/// A shortcut of another application the user keeps on the cheat sheet. COSMIC knows nothing of
/// it, so it is only shown and searched.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub app: String,
    pub title: String,
    /// Typed keys such as `Ctrl+Shift+P`. Commas separate alternatives and spaces the steps of a
    /// sequence, as in `Ctrl+K Ctrl+S`.
    pub keys: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Shortcut(Action),
    /// The note at this index of the notes.
    Note(usize),
}

/// One way to trigger an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    /// Key cap labels per step: one step for a shortcut, several for a note's sequence.
    pub steps: Vec<Vec<String>>,
    /// The COSMIC binding, or the note's keys when they parse as one.
    pub binding: Option<Binding>,
    /// COSMIC ships this binding for the action.
    pub is_default: bool,
    /// A default binding the user removed or gave to another action.
    pub disabled: bool,
}

impl Keys {
    fn shortcut(binding: &Binding, is_default: bool, disabled: bool) -> Self {
        Self {
            steps: vec![names::key_labels(binding)],
            binding: Some(binding.clone()),
            is_default,
            disabled,
        }
    }

    fn note(alternative: &str) -> Option<Self> {
        let raw: Vec<&str> = alternative.split_whitespace().collect();
        let steps: Vec<Vec<String>> = raw
            .iter()
            .map(|step| {
                step.split('+')
                    .map(str::trim)
                    .filter(|key| !key.is_empty())
                    .map(names::normalize_key)
                    .collect()
            })
            .collect();
        if steps.is_empty() {
            return None;
        }
        let binding = match raw.as_slice() {
            [only] => crate::search::parse_binding(only),
            _ => None,
        };
        Some(Self {
            steps,
            binding,
            is_default: false,
            disabled: false,
        })
    }

    /// The keys as they are typed, such as `Super+Shift+T`.
    pub fn text(&self) -> String {
        match &self.binding {
            Some(binding) if self.steps.len() == 1 => binding.to_string(),
            _ => self
                .steps
                .iter()
                .map(|step| step.join("+"))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub source: Source,
    pub name: String,
    pub category: Category,
    /// The entry's place in its category.
    pub rank: usize,
    /// Active keys first, then the disabled defaults.
    pub keys: Vec<Keys>,
    /// What a command or system action runs.
    pub command: Option<String>,
    /// The bindings differ from COSMIC's defaults.
    pub modified: bool,
}

impl Entry {
    pub fn action(&self) -> Option<&Action> {
        match &self.source {
            Source::Shortcut(action) => Some(action),
            Source::Note(_) => None,
        }
    }

    pub fn active_keys(&self) -> impl Iterator<Item = &Keys> {
        self.keys.iter().filter(|keys| !keys.disabled)
    }

    pub fn has_defaults(&self) -> bool {
        self.keys.iter().any(|keys| keys.is_default)
    }

    pub fn is_custom_command(&self) -> bool {
        matches!(self.action(), Some(Action::Spawn(_)))
    }

    /// The description a new binding of this entry carries: a custom command's name.
    pub fn description(&self) -> Option<String> {
        self.is_custom_command().then(|| self.name.clone())
    }
}

/// The shortcuts COSMIC applies: the defaults, with the user's custom bindings over them.
pub fn merged(defaults: &Shortcuts, custom: &Shortcuts) -> Shortcuts {
    let mut merged = defaults.clone();
    for (binding, action) in custom.iter() {
        merged.0.remove(binding);
        merged.0.insert(binding.clone(), action.clone());
    }
    merged
}

fn sort_key(keys: &Keys) -> (bool, bool, usize, String) {
    (
        keys.disabled,
        !keys.is_default,
        keys.steps.iter().map(Vec::len).sum(),
        keys.text(),
    )
}

fn shortcut_entry(
    action: &Action,
    defaults: &Shortcuts,
    merged: &Shortcuts,
    system_actions: &SystemActions,
) -> Entry {
    let mut keys: Vec<Keys> = merged
        .shortcuts(action)
        .map(|binding| Keys::shortcut(binding, defaults.0.get(binding) == Some(action), false))
        .chain(
            defaults
                .shortcuts(action)
                .filter(|binding| merged.0.get(binding) != Some(action))
                .map(|binding| Keys::shortcut(binding, true, true)),
        )
        .collect();
    keys.sort_by_key(sort_key);

    let (category, rank) = names::category(action);
    let name = match action {
        Action::Spawn(_) => merged
            .shortcuts(action)
            .filter_map(|binding| binding.description.clone())
            .filter(|description| !description.trim().is_empty())
            .min()
            .unwrap_or_else(|| names::action_name(action)),
        _ => names::action_name(action),
    };
    let command = match action {
        Action::Spawn(command) => Some(command.clone()),
        Action::System(system) => system_actions.get(system).cloned(),
        _ => None,
    };
    Entry {
        source: Source::Shortcut(action.clone()),
        name,
        category,
        rank,
        modified: keys.iter().any(|keys| !keys.is_default || keys.disabled),
        keys,
        command,
    }
}

fn note_entry(index: usize, note: &Note) -> Entry {
    Entry {
        source: Source::Note(index),
        name: note.title.trim().to_string(),
        category: Category::Note(note.app.trim().to_string()),
        rank: index,
        keys: note.keys.split(',').filter_map(Keys::note).collect(),
        command: None,
        modified: false,
    }
}

/// Every entry of the cheat sheet, in the order it is shown.
pub fn entries(
    defaults: &Shortcuts,
    custom: &Shortcuts,
    system_actions: &SystemActions,
    notes: &[Note],
) -> Vec<Entry> {
    let merged = merged(defaults, custom);
    let actions: BTreeSet<&Action> = merged
        .0
        .values()
        .chain(defaults.0.values())
        .filter(|action| **action != Action::Disable)
        .collect();
    let mut entries: Vec<Entry> = actions
        .into_iter()
        .map(|action| shortcut_entry(action, defaults, &merged, system_actions))
        .chain(
            notes
                .iter()
                .enumerate()
                .map(|(i, note)| note_entry(i, note)),
        )
        .collect();
    entries.sort_by(|a, b| {
        (&a.category, a.rank, a.name.to_lowercase()).cmp(&(
            &b.category,
            b.rank,
            b.name.to_lowercase(),
        ))
    });
    entries
}
