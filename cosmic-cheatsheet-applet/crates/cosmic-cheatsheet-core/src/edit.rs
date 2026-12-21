//! Changes to the user's custom shortcuts, the only part of COSMIC's shortcut config that is
//! written. Each function returns the new custom map and leaves the old one as it was.
//!
//! The rules are those of COSMIC Settings (`pages/input/keyboard/shortcuts/common.rs`): a default
//! binding is removed by binding it to `Disable`, and a custom binding by deleting it.

use std::fmt;

use cosmic_settings_config::shortcuts::{Action, Binding, Shortcuts};

use crate::model::merged;
use crate::search::parse_binding;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invalid {
    Empty,
    Unparsable(String),
    /// Modifiers without a key; only Super works alone.
    NoKey,
    /// A key that would stop typing, such as a letter, without a modifier.
    NeedsModifier,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Invalid::Empty => f.write_str("Type or press a key combination"),
            Invalid::Unparsable(keys) => write!(f, "{keys} is not a key combination"),
            Invalid::NoKey => f.write_str("Add a key to the modifiers"),
            Invalid::NeedsModifier => f.write_str("This key needs a modifier such as Super"),
        }
    }
}

/// Checks that a binding can be bound.
pub fn validate(binding: &Binding) -> Result<(), Invalid> {
    if binding.is_set() {
        Ok(())
    } else if binding.key.is_none() {
        Err(Invalid::NoKey)
    } else {
        Err(Invalid::NeedsModifier)
    }
}

/// Parses and checks typed keys.
pub fn parse(text: &str) -> Result<Binding, Invalid> {
    if text.trim().is_empty() {
        return Err(Invalid::Empty);
    }
    let binding =
        parse_binding(text).ok_or_else(|| Invalid::Unparsable(text.trim().to_string()))?;
    validate(&binding)?;
    Ok(binding)
}

/// The action a binding already triggers, if any.
pub fn conflict(defaults: &Shortcuts, custom: &Shortcuts, binding: &Binding) -> Option<Action> {
    merged(defaults, custom)
        .0
        .get(binding)
        .filter(|action| **action != Action::Disable)
        .cloned()
}

fn with(custom: &Shortcuts, binding: Binding, action: Action) -> Shortcuts {
    let mut custom = custom.clone();
    // A map keeps its old key on insert, and the key holds the description.
    custom.0.remove(&binding);
    custom.0.insert(binding, action);
    custom
}

fn without(custom: &Shortcuts, binding: &Binding) -> Shortcuts {
    let mut custom = custom.clone();
    custom.0.remove(binding);
    custom
}

/// Removes a binding: a default one is disabled, a custom one deleted.
pub fn remove(defaults: &Shortcuts, custom: &Shortcuts, binding: &Binding) -> Shortcuts {
    match defaults.0.get(binding) {
        Some(action) if *action != Action::Disable => {
            with(custom, binding.clone(), Action::Disable)
        }
        _ => without(custom, binding),
    }
}

/// Binds keys to an action, over whatever they did before.
pub fn add(
    defaults: &Shortcuts,
    custom: &Shortcuts,
    binding: Binding,
    action: Action,
) -> Shortcuts {
    if defaults.0.get(&binding) == Some(&action) && binding.description.is_none() {
        without(custom, &binding)
    } else {
        with(custom, binding, action)
    }
}

/// Moves an action from one binding to another. A custom command keeps its name.
pub fn replace(
    defaults: &Shortcuts,
    custom: &Shortcuts,
    old: &Binding,
    mut new: Binding,
    action: Action,
) -> Shortcuts {
    if new.description.is_none() {
        new.description.clone_from(&description(custom, old));
    }
    let custom = remove(defaults, custom, old);
    add(defaults, &custom, new, action)
}

fn description(custom: &Shortcuts, binding: &Binding) -> Option<String> {
    custom
        .0
        .get_key_value(binding)
        .and_then(|(key, _)| key.description.clone())
}

/// A new custom command, named by the binding's description.
pub fn add_command(
    defaults: &Shortcuts,
    custom: &Shortcuts,
    name: &str,
    command: &str,
    mut binding: Binding,
) -> Shortcuts {
    let name = name.trim();
    binding.description = (!name.is_empty()).then(|| name.to_string());
    add(
        defaults,
        custom,
        binding,
        Action::Spawn(command.trim().to_string()),
    )
}

/// Gives an action back its default bindings and drops the ones the user added.
pub fn reset(defaults: &Shortcuts, custom: &Shortcuts, action: &Action) -> Shortcuts {
    let mut custom = custom.clone();
    custom
        .0
        .retain(|binding, bound| bound != action && defaults.0.get(binding) != Some(action));
    custom
}

/// Deletes every binding of an action, as for a custom command.
pub fn delete(defaults: &Shortcuts, custom: &Shortcuts, action: &Action) -> Shortcuts {
    let bindings: Vec<Binding> = merged(defaults, custom)
        .shortcuts(action)
        .cloned()
        .collect();
    bindings.iter().fold(custom.clone(), |custom, binding| {
        remove(defaults, &custom, binding)
    })
}
