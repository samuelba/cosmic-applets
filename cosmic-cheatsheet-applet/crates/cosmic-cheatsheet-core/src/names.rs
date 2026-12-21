//! What an action is called and where it belongs, as COSMIC Settings names and groups it.
//!
//! The names and the action lists of each category are ported from cosmic-settings
//! (`pages/input/keyboard/shortcuts`), so the cheat sheet reads like Settings does.

#![allow(deprecated)]

use cosmic_settings_config::shortcuts::action::{
    Direction, FocusDirection, Orientation, ResizeDirection, System,
};
use cosmic_settings_config::shortcuts::{Action, Binding};

/// A section of the cheat sheet, in the order the sections are shown.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Navigate,
    MoveWindows,
    ManageWindows,
    WindowTiling,
    System,
    Accessibility,
    Custom,
    /// The user's own notes for one application.
    Note(String),
}

impl Category {
    pub const SHORTCUTS: [Category; 7] = [
        Category::Navigate,
        Category::MoveWindows,
        Category::ManageWindows,
        Category::WindowTiling,
        Category::System,
        Category::Accessibility,
        Category::Custom,
    ];

    pub fn title(&self) -> &str {
        match self {
            Category::Navigate => "Navigate",
            Category::MoveWindows => "Move windows",
            Category::ManageWindows => "Manage windows",
            Category::WindowTiling => "Window tiling",
            Category::System => "System",
            Category::Accessibility => "Accessibility",
            Category::Custom => "Custom",
            Category::Note(app) => app,
        }
    }

    /// The name a category is hidden by in the settings.
    pub fn key(&self) -> String {
        match self {
            Category::Note(app) => format!("note:{app}"),
            other => other.title().to_lowercase().replace(' ', "-"),
        }
    }
}

const NAVIGATE: &[Action] = &[
    Action::Focus(FocusDirection::Left),
    Action::Focus(FocusDirection::Right),
    Action::Focus(FocusDirection::Up),
    Action::Focus(FocusDirection::Down),
    Action::Focus(FocusDirection::In),
    Action::Focus(FocusDirection::Out),
    Action::PreviousWorkspace,
    Action::NextWorkspace,
    Action::LastWorkspace,
    Action::SwitchOutput(Direction::Left),
    Action::SwitchOutput(Direction::Right),
    Action::SwitchOutput(Direction::Up),
    Action::SwitchOutput(Direction::Down),
    Action::Workspace(1),
    Action::Workspace(2),
    Action::Workspace(3),
    Action::Workspace(4),
    Action::Workspace(5),
    Action::Workspace(6),
    Action::Workspace(7),
    Action::Workspace(8),
    Action::Workspace(9),
    Action::PreviousOutput,
    Action::NextOutput,
];

const MOVE_WINDOWS: &[Action] = &[
    Action::Move(Direction::Down),
    Action::Move(Direction::Left),
    Action::Move(Direction::Right),
    Action::Move(Direction::Up),
    Action::MoveToPreviousWorkspace,
    Action::MoveToNextWorkspace,
    Action::MoveToLastWorkspace,
    Action::MoveToWorkspace(1),
    Action::MoveToWorkspace(2),
    Action::MoveToWorkspace(3),
    Action::MoveToWorkspace(4),
    Action::MoveToWorkspace(5),
    Action::MoveToWorkspace(6),
    Action::MoveToWorkspace(7),
    Action::MoveToWorkspace(8),
    Action::MoveToWorkspace(9),
    Action::MoveToOutput(Direction::Down),
    Action::MoveToOutput(Direction::Left),
    Action::MoveToOutput(Direction::Right),
    Action::MoveToOutput(Direction::Up),
    Action::MoveToPreviousOutput,
    Action::MoveToNextOutput,
    Action::MigrateWorkspaceToOutput(Direction::Down),
    Action::MigrateWorkspaceToOutput(Direction::Left),
    Action::MigrateWorkspaceToOutput(Direction::Right),
    Action::MigrateWorkspaceToOutput(Direction::Up),
    Action::MigrateWorkspaceToPreviousOutput,
    Action::MigrateWorkspaceToNextOutput,
];

const MANAGE_WINDOWS: &[Action] = &[
    Action::Close,
    Action::Maximize,
    Action::Fullscreen,
    Action::Minimize,
    Action::Resizing(ResizeDirection::Inwards),
    Action::Resizing(ResizeDirection::Outwards),
    Action::ToggleSticky,
];

const WINDOW_TILING: &[Action] = &[
    Action::ToggleTiling,
    Action::ToggleStacking,
    Action::ToggleWindowFloating,
    Action::ToggleOrientation,
    Action::Orientation(Orientation::Horizontal),
    Action::Orientation(Orientation::Vertical),
    Action::SwapWindow,
];

const SYSTEM: &[Action] = &[
    Action::System(System::AppLibrary),
    Action::System(System::DisplayToggle),
    Action::System(System::Launcher),
    Action::System(System::WorkspaceOverview),
    Action::System(System::WindowSwitcher),
    Action::System(System::WindowSwitcherPrevious),
    Action::System(System::LogOut),
    Action::System(System::LockScreen),
    Action::System(System::Suspend),
    Action::System(System::PowerOff),
    Action::System(System::VolumeLower),
    Action::System(System::VolumeRaise),
    Action::System(System::Mute),
    Action::System(System::MuteMic),
    Action::System(System::PlayPause),
    Action::System(System::PlayNext),
    Action::System(System::PlayPrev),
    Action::System(System::BrightnessDown),
    Action::System(System::BrightnessUp),
    Action::System(System::KeyboardBrightnessDown),
    Action::System(System::KeyboardBrightnessUp),
    Action::System(System::InputSourceSwitch),
    Action::System(System::Screenshot),
    Action::System(System::Terminal),
    Action::System(System::HomeFolder),
    Action::System(System::WebBrowser),
    Action::System(System::TouchpadToggle),
    Action::Terminate,
    Action::Debug,
];

const ACCESSIBILITY: &[Action] = &[
    Action::System(System::ScreenReader),
    Action::ZoomIn,
    Action::ZoomOut,
];

fn send_as_move(action: &Action) -> Action {
    match action {
        Action::SendToLastWorkspace => Action::MoveToLastWorkspace,
        Action::SendToNextOutput => Action::MoveToNextOutput,
        Action::SendToNextWorkspace => Action::MoveToNextWorkspace,
        Action::SendToOutput(direction) => Action::MoveToOutput(*direction),
        Action::SendToPreviousOutput => Action::MoveToPreviousOutput,
        Action::SendToPreviousWorkspace => Action::MoveToPreviousWorkspace,
        Action::SendToWorkspace(number) => Action::MoveToWorkspace(*number),
        other => other.clone(),
    }
}

/// The category of an action, and its place within it.
pub fn category(action: &Action) -> (Category, usize) {
    let action = send_as_move(action);
    let lists = [
        (Category::Navigate, NAVIGATE),
        (Category::MoveWindows, MOVE_WINDOWS),
        (Category::ManageWindows, MANAGE_WINDOWS),
        (Category::WindowTiling, WINDOW_TILING),
        (Category::System, SYSTEM),
        (Category::Accessibility, ACCESSIBILITY),
    ];
    for (category, actions) in lists {
        if let Some(rank) = actions.iter().position(|a| *a == action) {
            return (category, rank);
        }
    }
    match action {
        Action::Workspace(n) => (Category::Navigate, NAVIGATE.len() + usize::from(n)),
        Action::MoveToWorkspace(n) => (Category::MoveWindows, MOVE_WINDOWS.len() + usize::from(n)),
        _ => (Category::Custom, usize::MAX),
    }
}

fn direction(direction: Direction) -> &'static str {
    match direction {
        Direction::Left => "left",
        Direction::Right => "right",
        Direction::Up => "up",
        Direction::Down => "down",
    }
}

fn system_name(system: &System) -> &'static str {
    match system {
        System::AppLibrary => "Open the app library",
        System::BrightnessDown => "Decrease display brightness",
        System::BrightnessUp => "Increase display brightness",
        System::DisplayToggle => "Toggle internal display",
        System::HomeFolder => "Open home folder",
        System::InputSourceSwitch => "Switch keyboard language input source",
        System::KeyboardBrightnessDown => "Decrease keyboard brightness",
        System::KeyboardBrightnessUp => "Increase keyboard brightness",
        System::Launcher => "Open the Launcher",
        System::LockScreen => "Lock the screen",
        System::LogOut => "Log Out",
        System::Mute => "Mute audio output",
        System::MuteMic => "Mute microphone input",
        System::PlayPause => "Play/pause",
        System::PlayNext => "Next track",
        System::PlayPrev => "Previous track",
        System::PowerOff => "Power off",
        System::ScreenReader => "Screen reader",
        System::Screenshot => "Take a screenshot",
        System::Suspend => "Suspend",
        System::Terminal => "Open a terminal",
        System::TouchpadToggle => "Toggle touchpad",
        System::VolumeLower => "Decrease audio output volume",
        System::VolumeRaise => "Increase audio output volume",
        System::WebBrowser => "Open a web browser",
        System::WindowSwitcher => "Switch between open windows",
        System::WindowSwitcherPrevious => "Switch between open windows reversed",
        System::WorkspaceOverview => "Open the workspace overview",
    }
}

fn focus(focus: FocusDirection) -> &'static str {
    match focus {
        FocusDirection::Left => "left",
        FocusDirection::Right => "right",
        FocusDirection::Up => "up",
        FocusDirection::Down => "down",
        FocusDirection::In => "in",
        FocusDirection::Out => "out",
    }
}

/// What an action is called. A command is called by its own text.
pub fn action_name(action: &Action) -> String {
    let name = match send_as_move(action) {
        Action::Focus(f) => return format!("Focus window {}", focus(f)),
        Action::Workspace(n) => return format!("Switch to workspace {n}"),
        Action::Move(d) => return format!("Move window {}", direction(d)),
        Action::MoveToOutput(d) => return format!("Move window one monitor {}", direction(d)),
        Action::MoveToWorkspace(n) => return format!("Move window to workspace {n}"),
        Action::SwitchOutput(d) => return format!("Switch to output {}", direction(d)),
        Action::MigrateWorkspaceToOutput(d) => {
            return format!("Migrate workspace to output {}", direction(d));
        }
        Action::Spawn(command) => return command,
        Action::System(system) => system_name(&system),
        Action::Close => "Close window",
        Action::Debug => "Debug overlay",
        Action::Disable => "Disabled",
        Action::LastWorkspace => "Focus last workspace",
        Action::Maximize => "Maximize window",
        Action::Fullscreen => "Fullscreen window",
        Action::Minimize => "Minimize window",
        Action::MoveToLastWorkspace => "Move window to last workspace",
        Action::MoveToNextOutput => "Move window to next display",
        Action::MoveToNextWorkspace => "Move window to next workspace",
        Action::MoveToPreviousWorkspace => "Move window to previous workspace",
        Action::MoveToPreviousOutput => "Move window to previous display",
        Action::NextOutput => "Focus next output",
        Action::NextWorkspace => "Focus next workspace",
        Action::Orientation(Orientation::Horizontal) => "Set horizontal orientation",
        Action::Orientation(Orientation::Vertical) => "Set vertical orientation",
        Action::PreviousOutput => "Focus previous output",
        Action::PreviousWorkspace => "Focus previous workspace",
        Action::Resizing(ResizeDirection::Inwards) => "Resize window inwards",
        Action::Resizing(ResizeDirection::Outwards) => "Resize window outwards",
        Action::SwapWindow => "Swap window",
        Action::ToggleOrientation => "Toggle orientation",
        Action::ToggleStacking => "Toggle window stacking",
        Action::ToggleSticky => "Toggle sticky window",
        Action::ToggleTiling => "Toggle window tiling",
        Action::ToggleWindowFloating => "Toggle window floating",
        Action::MigrateWorkspaceToNextOutput => "Migrate workspace to next output",
        Action::MigrateWorkspaceToPreviousOutput => "Migrate workspace to previous output",
        Action::Terminate => "Quit the desktop session",
        Action::ZoomIn => "Zoom in",
        Action::ZoomOut => "Zoom out",
        Action::SendToLastWorkspace
        | Action::SendToNextOutput
        | Action::SendToNextWorkspace
        | Action::SendToOutput(_)
        | Action::SendToPreviousOutput
        | Action::SendToPreviousWorkspace
        | Action::SendToWorkspace(_) => unreachable!("send_as_move maps these"),
    };
    name.to_string()
}

/// The keys of a binding, one label per key, as they are printed on key caps.
pub fn key_labels(binding: &Binding) -> Vec<String> {
    let modifiers = &binding.modifiers;
    let mut labels: Vec<String> = [
        (modifiers.logo, "Super"),
        (modifiers.ctrl, "Ctrl"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, label)| label.to_string())
    .collect();
    if binding.key.is_some() {
        if let Some(name) = binding.to_string().rsplit('+').next() {
            labels.push(key_label(name));
        }
    } else if let Some(keycode) = binding.keycode {
        labels.push(format!("Key {keycode}"));
    }
    labels
}

/// The modifier a typed word means, so Win, Meta, Logo and Cmd find Super, and Control finds Ctrl.
pub fn modifier(word: &str) -> Option<&'static str> {
    match word.trim().to_lowercase().as_str() {
        "super" | "win" | "windows" | "meta" | "logo" | "cmd" | "command" | "mod4" => Some("Super"),
        "ctrl" | "control" | "ctl" => Some("Ctrl"),
        "alt" | "opt" | "option" | "mod1" => Some("Alt"),
        "shift" => Some("Shift"),
        _ => None,
    }
}

/// The xkb name of a key typed as it is printed on a key cap, such as `Esc` or `PgUp`.
pub fn key_name(word: &str) -> String {
    let name = match word.trim().to_lowercase().as_str() {
        "esc" => "Escape",
        "enter" => "Return",
        "pgup" | "pageup" => "Prior",
        "pgdn" | "pagedown" => "Next",
        "prtsc" | "printscreen" => "Print",
        "del" => "Delete",
        "ins" => "Insert",
        "space" => "space",
        "←" => "Left",
        "→" => "Right",
        "↑" => "Up",
        "↓" => "Down",
        "/" => "slash",
        "\\" => "backslash",
        "." => "period",
        "," => "comma",
        "-" => "minus",
        "=" => "equal",
        ";" => "semicolon",
        "'" => "apostrophe",
        "`" => "grave",
        "[" => "bracketleft",
        "]" => "bracketright",
        _ => return word.trim().to_string(),
    };
    name.to_string()
}

/// A typed key as it is printed on a key cap.
pub fn normalize_key(word: &str) -> String {
    modifier(word).map_or_else(|| key_label(&key_name(word)), str::to_string)
}

/// A key's xkb name as it is printed on a key cap.
pub fn key_label(name: &str) -> String {
    let label = match name {
        "Return" => "Enter",
        "Escape" => "Esc",
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        "space" => "Space",
        "Print" => "PrtSc",
        "Prior" => "PgUp",
        "Next" => "PgDn",
        "BackSpace" => "Backspace",
        "slash" => "/",
        "backslash" => "\\",
        "period" => ".",
        "comma" => ",",
        "minus" => "-",
        "plus" => "+",
        "equal" => "=",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave" => "`",
        "bracketleft" => "[",
        "bracketright" => "]",
        _ => {
            if let Some(media) = name.strip_prefix("XF86") {
                return media.to_string();
            }
            let mut chars = name.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) => c.to_uppercase().collect(),
                _ => name.to_string(),
            };
        }
    };
    label.to_string()
}
