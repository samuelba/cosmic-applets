//! The defaults and the user's custom shortcuts, merged into the cheat sheet's entries.

#![allow(deprecated)]

mod common;

use common::{entries, entry, named, texts};
use cosmic_cheatsheet_core::action::{
    Direction, FocusDirection, Orientation, ResizeDirection, System,
};
use cosmic_cheatsheet_core::names::{self, Category};
use cosmic_cheatsheet_core::{Action, Source};

#[test]
fn a_custom_binding_adds_to_the_defaults_of_its_action() {
    let entries = entries();
    let terminal = entry(&entries, &Action::System(System::Terminal));
    assert_eq!(terminal.name, "Open a terminal");
    assert_eq!(terminal.category, Category::System);
    assert_eq!(texts(terminal), ["Super+t", "Super+y"]);
    assert!(terminal.keys[0].is_default && !terminal.keys[1].is_default);
    assert_eq!(terminal.keys[1].steps, [["Super", "Y"]]);
    assert_eq!(terminal.command.as_deref(), Some("cosmic-term"));
    assert!(terminal.modified);
}

#[test]
fn a_disabled_default_stays_listed_after_the_active_keys() {
    let entries = entries();
    let maximize = entry(&entries, &Action::Maximize);
    assert_eq!(texts(maximize), ["Super+m", "-Super+f"]);
    assert_eq!(maximize.active_keys().count(), 1);
    assert!(maximize.modified && maximize.has_defaults());
}

#[test]
fn an_action_whose_only_default_was_taken_is_listed_without_keys() {
    let entries = entries();
    let tiling = entry(&entries, &Action::ToggleTiling);
    assert_eq!(texts(tiling), ["-Super+y"]);
    assert_eq!(tiling.active_keys().count(), 0);
}

#[test]
fn untouched_actions_are_not_modified() {
    let entries = entries();
    let focus = entry(&entries, &Action::Focus(FocusDirection::Left));
    assert_eq!(focus.name, "Focus window left");
    assert_eq!(focus.category, Category::Navigate);
    assert_eq!(texts(focus), ["Super+Left", "Super+h"]);
    assert_eq!(focus.keys[0].steps, [["Super", "←"]]);
    assert!(!focus.modified);
    assert_eq!(focus.command, None);
}

#[test]
fn custom_commands_are_named_by_their_description() {
    let entries = entries();
    let kirie = named(&entries, "Kirie Screenshot");
    assert_eq!(kirie.category, Category::Custom);
    assert_eq!(kirie.command.as_deref(), Some("kirie capture"));
    assert!(kirie.is_custom_command() && kirie.modified);
    assert_eq!(kirie.description().as_deref(), Some("Kirie Screenshot"));
    assert_eq!(kirie.keys[0].steps, [["Super", "Ctrl", "Shift", "S"]]);
    assert_eq!(named(&entries, "Dropshade").keys[0].steps, [["F12"]]);
}

#[test]
fn a_command_without_a_description_is_named_by_its_command() {
    let mut custom = common::custom();
    custom.0.insert(
        common::keys("Super+Shift+Return"),
        Action::Spawn("alacritty".into()),
    );
    let entries = common::entries_of(&common::defaults(), &custom);
    let alacritty = entry(&entries, &Action::Spawn("alacritty".into()));
    assert_eq!(alacritty.name, "alacritty");
    assert_eq!(alacritty.keys[0].steps, [["Super", "Shift", "Enter"]]);
}

#[test]
fn super_alone_and_media_keys_have_labels() {
    let entries = entries();
    let launcher = entry(&entries, &Action::System(System::Launcher));
    assert_eq!(launcher.keys[0].steps, [["Super"]]);
    let volume = entry(&entries, &Action::System(System::VolumeRaise));
    assert_eq!(volume.keys[0].steps, [["AudioRaiseVolume"]]);
    let zoom = entry(&entries, &Action::ZoomIn);
    assert_eq!(zoom.category, Category::Accessibility);
    assert_eq!(zoom.keys[0].steps, [["Super", "Alt", "="]]);
    let screenshot = entry(&entries, &Action::System(System::Screenshot));
    assert_eq!(texts(screenshot), ["Print", "Ctrl+Shift+Menu"]);
    assert_eq!(screenshot.keys[0].steps, [["PrtSc"]]);
}

#[test]
fn entries_are_ordered_by_category_then_as_settings_lists_them() {
    let entries = entries();
    let categories: Vec<&Category> = entries.iter().map(|entry| &entry.category).collect();
    let mut sorted = categories.clone();
    sorted.sort();
    assert_eq!(categories, sorted);
    let navigate: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.category == Category::Navigate)
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(navigate, ["Focus window left", "Switch to workspace 1"]);
    let system: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.category == Category::System)
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(
        system,
        [
            "Open the Launcher",
            "Lock the screen",
            "Increase audio output volume",
            "Take a screenshot",
            "Open a terminal",
            "Quit the desktop session"
        ]
    );
    let custom: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.category == Category::Custom)
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(custom, ["Dropshade", "Kirie Screenshot"]);
}

#[test]
fn notes_follow_the_shortcuts_grouped_by_app() {
    let entries = entries();
    let tail: Vec<(&str, &str)> = entries
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(|entry| (entry.category.title(), entry.name.as_str()))
        .collect();
    assert_eq!(
        tail,
        [
            ("Firefox", "Reopen closed tab"),
            ("VS Code", "Command palette"),
            ("VS Code", "Keyboard shortcuts")
        ]
    );
    let palette = named(&entries, "Command palette");
    assert_eq!(palette.source, Source::Note(0));
    assert_eq!(palette.action(), None);
    assert!(!palette.modified && !palette.has_defaults());
    assert_eq!(texts(palette), ["Ctrl+Shift+p", "F1"]);
    assert_eq!(palette.keys[0].steps, [["Ctrl", "Shift", "P"]]);
    let sequence = named(&entries, "Keyboard shortcuts");
    assert_eq!(sequence.keys[0].steps, [["Ctrl", "K"], ["Ctrl", "S"]]);
    assert_eq!(sequence.keys[0].binding, None);
    assert_eq!(texts(sequence), ["Ctrl+K Ctrl+S"]);
}

#[test]
fn categories_have_titles_and_keys() {
    let titles: Vec<&str> = Category::SHORTCUTS.iter().map(Category::title).collect();
    assert_eq!(
        titles,
        [
            "Navigate",
            "Move windows",
            "Manage windows",
            "Window tiling",
            "System",
            "Accessibility",
            "Custom"
        ]
    );
    assert_eq!(Category::MoveWindows.key(), "move-windows");
    assert_eq!(Category::Note("Firefox".into()).key(), "note:Firefox");
}

fn every_action() -> Vec<Action> {
    let directions = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];
    let focus = [
        FocusDirection::Left,
        FocusDirection::Right,
        FocusDirection::Up,
        FocusDirection::Down,
        FocusDirection::In,
        FocusDirection::Out,
    ];
    let systems = [
        System::AppLibrary,
        System::BrightnessDown,
        System::BrightnessUp,
        System::DisplayToggle,
        System::HomeFolder,
        System::InputSourceSwitch,
        System::KeyboardBrightnessDown,
        System::KeyboardBrightnessUp,
        System::Launcher,
        System::LockScreen,
        System::LogOut,
        System::Mute,
        System::MuteMic,
        System::PlayPause,
        System::PlayNext,
        System::PlayPrev,
        System::PowerOff,
        System::ScreenReader,
        System::Screenshot,
        System::Suspend,
        System::Terminal,
        System::TouchpadToggle,
        System::VolumeLower,
        System::VolumeRaise,
        System::WebBrowser,
        System::WindowSwitcher,
        System::WindowSwitcherPrevious,
        System::WorkspaceOverview,
    ];
    let mut actions = vec![
        Action::Close,
        Action::Debug,
        Action::LastWorkspace,
        Action::Maximize,
        Action::Fullscreen,
        Action::MigrateWorkspaceToNextOutput,
        Action::MigrateWorkspaceToPreviousOutput,
        Action::Minimize,
        Action::MoveToLastWorkspace,
        Action::MoveToNextOutput,
        Action::MoveToNextWorkspace,
        Action::MoveToPreviousOutput,
        Action::MoveToPreviousWorkspace,
        Action::NextOutput,
        Action::NextWorkspace,
        Action::Orientation(Orientation::Horizontal),
        Action::Orientation(Orientation::Vertical),
        Action::PreviousOutput,
        Action::PreviousWorkspace,
        Action::Resizing(ResizeDirection::Inwards),
        Action::Resizing(ResizeDirection::Outwards),
        Action::SendToLastWorkspace,
        Action::SendToNextOutput,
        Action::SendToNextWorkspace,
        Action::SendToPreviousOutput,
        Action::SendToPreviousWorkspace,
        Action::SendToWorkspace(3),
        Action::SwapWindow,
        Action::Terminate,
        Action::ToggleOrientation,
        Action::ToggleStacking,
        Action::ToggleSticky,
        Action::ToggleTiling,
        Action::ToggleWindowFloating,
        Action::Workspace(12),
        Action::MoveToWorkspace(12),
        Action::ZoomIn,
        Action::ZoomOut,
    ];
    actions.extend(focus.map(Action::Focus));
    for d in directions {
        actions.extend([
            Action::Move(d),
            Action::MoveToOutput(d),
            Action::MigrateWorkspaceToOutput(d),
            Action::SendToOutput(d),
            Action::SwitchOutput(d),
        ]);
    }
    actions.extend(systems.map(Action::System));
    actions
}

#[test]
fn every_action_of_cosmic_has_a_name_and_a_category() {
    for action in every_action() {
        let name = names::action_name(&action);
        assert!(!name.is_empty(), "{action:?}");
        assert_ne!(name, "Disabled", "{action:?}");
        let (category, _) = names::category(&action);
        assert_ne!(category, Category::Custom, "{action:?}");
    }
    assert_eq!(names::action_name(&Action::Disable), "Disabled");
    assert_eq!(
        names::action_name(&Action::SendToWorkspace(3)),
        "Move window to workspace 3"
    );
    assert_eq!(
        names::category(&Action::Spawn("x".into())).0,
        Category::Custom
    );
    assert!(names::category(&Action::Workspace(12)).1 > names::category(&Action::Workspace(9)).1);
}

#[test]
fn typed_keys_read_as_key_caps() {
    let labels: Vec<String> = [
        "win", "Control", "opt", "SHIFT", "esc", "pgdn", "/", "x", "F5",
    ]
    .into_iter()
    .map(names::normalize_key)
    .collect();
    assert_eq!(
        labels,
        [
            "Super", "Ctrl", "Alt", "Shift", "Esc", "PgDn", "/", "X", "F5"
        ]
    );
    for (name, label) in [
        ("Return", "Enter"),
        ("Right", "→"),
        ("Up", "↑"),
        ("Down", "↓"),
        ("space", "Space"),
        ("Prior", "PgUp"),
        ("BackSpace", "Backspace"),
        ("backslash", "\\"),
        ("period", "."),
        ("comma", ","),
        ("minus", "-"),
        ("plus", "+"),
        ("semicolon", ";"),
        ("apostrophe", "'"),
        ("grave", "`"),
        ("bracketleft", "["),
        ("bracketright", "]"),
        ("Delete", "Delete"),
    ] {
        assert_eq!(names::key_label(name), label);
    }
    for (word, name) in [
        ("enter", "Return"),
        ("pgup", "Prior"),
        ("prtsc", "Print"),
        ("del", "Delete"),
        ("ins", "Insert"),
        ("space", "space"),
        ("←", "Left"),
        ("→", "Right"),
        ("↑", "Up"),
        ("↓", "Down"),
        ("\\", "backslash"),
        (".", "period"),
        (",", "comma"),
        ("-", "minus"),
        ("=", "equal"),
        (";", "semicolon"),
        ("'", "apostrophe"),
        ("`", "grave"),
        ("[", "bracketleft"),
        ("]", "bracketright"),
    ] {
        assert_eq!(names::key_name(word), name);
    }
}

#[test]
fn a_keycode_binding_is_labelled_by_its_code() {
    let binding = cosmic_cheatsheet_core::Binding {
        modifiers: cosmic_cheatsheet_core::Modifiers::new().ctrl(),
        key: None,
        keycode: Some(49),
        description: None,
    };
    assert_eq!(names::key_labels(&binding), ["Ctrl", "Key 49"]);
}

#[test]
fn merged_shortcuts_let_custom_win() {
    let merged = cosmic_cheatsheet_core::merged(&common::defaults(), &common::custom());
    assert_eq!(
        merged.0.get(&common::keys("Super+y")),
        Some(&Action::System(System::Terminal))
    );
    assert_eq!(
        merged.0.get(&common::keys("Super+f")),
        Some(&Action::Disable)
    );
    let (kirie, _) = merged
        .0
        .get_key_value(&common::keys("Super+Ctrl+Shift+s"))
        .unwrap();
    assert_eq!(kirie.description.as_deref(), Some("Kirie Screenshot"));
}
