//! Edits of the custom shortcuts, with the rules COSMIC Settings follows.

mod common;

use common::{defaults, entries_of, entry, keys, named, texts};
use cosmic_cheatsheet_core::action::System;
use cosmic_cheatsheet_core::edit::{self, Invalid};
use cosmic_cheatsheet_core::{Action, Binding, Modifiers, Shortcuts};

fn custom() -> Shortcuts {
    common::custom()
}

#[test]
fn removing_a_default_binding_disables_it() {
    let new = edit::remove(&defaults(), &custom(), &keys("Super+q"));
    assert_eq!(new.0.get(&keys("Super+q")), Some(&Action::Disable));
    assert_eq!(custom().0.get(&keys("Super+q")), None);
    let entries = entries_of(&defaults(), &new);
    assert_eq!(
        texts(entry(&entries, &Action::Close)),
        ["Alt+F4", "-Super+q"]
    );
}

#[test]
fn removing_a_custom_binding_deletes_it() {
    let new = edit::remove(&defaults(), &custom(), &keys("Ctrl+Shift+Menu"));
    assert_eq!(new.0.get(&keys("Ctrl+Shift+Menu")), None);
    assert_eq!(new.0.len(), custom().0.len() - 1);
}

#[test]
fn removing_a_default_rebound_to_another_action_disables_it() {
    let new = edit::remove(&defaults(), &custom(), &keys("Super+y"));
    assert_eq!(new.0.get(&keys("Super+y")), Some(&Action::Disable));
}

#[test]
fn changing_a_default_binding_disables_the_old_keys() {
    let terminal = Action::System(System::Terminal);
    let new = edit::replace(
        &defaults(),
        &custom(),
        &keys("Super+t"),
        keys("Super+Return"),
        terminal.clone(),
    );
    assert_eq!(new.0.get(&keys("Super+t")), Some(&Action::Disable));
    assert_eq!(new.0.get(&keys("Super+Return")), Some(&terminal));
    let entries = entries_of(&defaults(), &new);
    assert_eq!(
        texts(entry(&entries, &terminal)),
        ["Super+Return", "Super+y", "-Super+t"]
    );
}

#[test]
fn changing_a_custom_command_keeps_its_name() {
    let dropshade = Action::Spawn("dropshade toggle".into());
    let new = edit::replace(
        &defaults(),
        &custom(),
        &keys("F12"),
        keys("F11"),
        dropshade.clone(),
    );
    assert_eq!(new.0.get(&keys("F12")), None);
    let (binding, action) = new.0.get_key_value(&keys("F11")).unwrap();
    assert_eq!(action, &dropshade);
    assert_eq!(binding.description.as_deref(), Some("Dropshade"));
    assert_eq!(
        named(&entries_of(&defaults(), &new), "Dropshade")
            .keys
            .len(),
        1
    );
}

#[test]
fn adding_back_a_disabled_default_drops_the_override() {
    let new = edit::add(&defaults(), &custom(), keys("Super+f"), Action::Maximize);
    assert_eq!(new.0.get(&keys("Super+f")), None);
    let entries = entries_of(&defaults(), &new);
    let maximize = entry(&entries, &Action::Maximize);
    assert_eq!(texts(maximize), ["Super+f", "Super+m"]);
    assert!(!maximize.modified);
}

#[test]
fn adding_a_second_binding_keeps_the_first() {
    let new = edit::add(&defaults(), &custom(), keys("Super+Ctrl+q"), Action::Close);
    let entries = entries_of(&defaults(), &new);
    assert_eq!(
        texts(entry(&entries, &Action::Close)),
        ["Alt+F4", "Super+q", "Super+Ctrl+q"]
    );
}

#[test]
fn a_conflict_names_the_action_that_holds_the_keys() {
    assert_eq!(
        edit::conflict(&defaults(), &custom(), &keys("Super+q")),
        Some(Action::Close)
    );
    assert_eq!(
        edit::conflict(&defaults(), &custom(), &keys("Super+y")),
        Some(Action::System(System::Terminal))
    );
    assert_eq!(
        edit::conflict(&defaults(), &custom(), &keys("Super+f")),
        None
    );
    assert_eq!(
        edit::conflict(&defaults(), &custom(), &keys("Super+Ctrl+Alt+F9")),
        None
    );
}

#[test]
fn replacing_a_conflict_takes_the_keys_over() {
    let terminal = Action::System(System::Terminal);
    let new = edit::add(&defaults(), &custom(), keys("Super+q"), terminal.clone());
    assert_eq!(new.0.get(&keys("Super+q")), Some(&terminal));
    let entries = entries_of(&defaults(), &new);
    assert_eq!(
        texts(entry(&entries, &Action::Close)),
        ["Alt+F4", "-Super+q"]
    );
}

#[test]
fn taking_over_a_command_drops_its_name() {
    let new = edit::add(&defaults(), &custom(), keys("F12"), Action::Close);
    let (binding, action) = new.0.get_key_value(&keys("F12")).unwrap();
    assert_eq!(action, &Action::Close);
    assert_eq!(binding.description, None);
}

#[test]
fn reset_gives_back_the_defaults_and_drops_additions() {
    let terminal = Action::System(System::Terminal);
    let changed = edit::replace(
        &defaults(),
        &custom(),
        &keys("Super+t"),
        keys("Super+Return"),
        terminal.clone(),
    );
    let new = edit::reset(&defaults(), &changed, &terminal);
    assert_eq!(new.0.get(&keys("Super+t")), None);
    assert_eq!(new.0.get(&keys("Super+Return")), None);
    assert_eq!(new.0.get(&keys("Super+y")), None);
    let entries = entries_of(&defaults(), &new);
    assert_eq!(texts(entry(&entries, &terminal)), ["Super+t"]);
    assert_eq!(texts(entry(&entries, &Action::ToggleTiling)), ["Super+y"]);

    let maximize = edit::reset(&defaults(), &custom(), &Action::Maximize);
    assert_eq!(maximize.0.get(&keys("Super+f")), None);
    assert_eq!(maximize.0.len(), custom().0.len() - 1);
}

#[test]
fn deleting_a_command_removes_all_its_bindings() {
    let dropshade = Action::Spawn("dropshade toggle".into());
    let twice = edit::add(&defaults(), &custom(), keys("Super+F12"), dropshade.clone());
    let new = edit::delete(&defaults(), &twice, &dropshade);
    assert!(new.0.values().all(|action| *action != dropshade));
    assert_eq!(new.0.len(), custom().0.len() - 1);
}

#[test]
fn a_new_command_is_named_by_its_description() {
    let new = edit::add_command(
        &defaults(),
        &custom(),
        " Notes ",
        " gnome-text-editor ",
        keys("Super+n"),
    );
    let (binding, action) = new.0.get_key_value(&keys("Super+n")).unwrap();
    assert_eq!(action, &Action::Spawn("gnome-text-editor".into()));
    assert_eq!(binding.description.as_deref(), Some("Notes"));
    let entries = entries_of(&defaults(), &new);
    assert_eq!(
        named(&entries, "Notes").command.as_deref(),
        Some("gnome-text-editor")
    );

    let unnamed = edit::add_command(&defaults(), &custom(), "", "foot", keys("Super+Shift+n"));
    let (binding, _) = unnamed.0.get_key_value(&keys("Super+Shift+n")).unwrap();
    assert_eq!(binding.description, None);
}

#[test]
fn typed_keys_are_checked() {
    assert_eq!(edit::parse("win+shift+t"), Ok(keys("Super+Shift+t")));
    assert_eq!(
        edit::parse("Super").map(|b| b.modifiers),
        Ok(Modifiers::new().logo())
    );
    assert_eq!(edit::parse("F12"), Ok(keys("F12")));
    assert_eq!(edit::parse("  "), Err(Invalid::Empty));
    assert_eq!(edit::parse("Super+Shift"), Err(Invalid::NoKey));
    assert_eq!(edit::parse("t"), Err(Invalid::NeedsModifier));
    assert_eq!(
        edit::parse("Super+Nope"),
        Err(Invalid::Unparsable("Super+Nope".into()))
    );
    assert_eq!(edit::validate(&keys("Super+t")), Ok(()));
    for (invalid, message) in [
        (Invalid::Empty, "Type or press a key combination"),
        (
            Invalid::Unparsable("x+y".into()),
            "x+y is not a key combination",
        ),
        (Invalid::NoKey, "Add a key to the modifiers"),
        (
            Invalid::NeedsModifier,
            "This key needs a modifier such as Super",
        ),
    ] {
        assert_eq!(invalid.to_string(), message);
    }
}

#[test]
fn custom_shortcuts_survive_a_ron_round_trip() {
    let mut custom = custom();
    custom.0.insert(
        Binding {
            modifiers: Modifiers::new().ctrl().alt(),
            key: None,
            keycode: Some(49),
            description: Some("By keycode".into()),
        },
        Action::Spawn("echo keycode".into()),
    );
    let text = ron::ser::to_string_pretty(&custom, ron::ser::PrettyConfig::default()).unwrap();
    let back: Shortcuts = ron::from_str(&text).unwrap();
    assert_eq!(back, custom);
    let by_code = back
        .0
        .keys()
        .find(|binding| binding.keycode.is_some())
        .unwrap();
    assert_eq!(by_code.keycode, Some(49));
    assert_eq!(by_code.description.as_deref(), Some("By keycode"));
    let (kirie, _) = back.0.get_key_value(&keys("Super+Ctrl+Shift+s")).unwrap();
    assert_eq!(kirie.description.as_deref(), Some("Kirie Screenshot"));
}
