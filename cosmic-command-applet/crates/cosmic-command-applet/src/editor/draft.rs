//! The menu as the editor changes it: what is selected, what can be undone, and whether it differs
//! from what was saved.

use cosmic_command_core::ToggleState;
use cosmic_command_core::file;
use cosmic_command_core::menu::DEFAULT_EVERY;
use cosmic_command_core::tree::{self, Path};
use cosmic_command_core::{
    Command, Icon, Item, Kind, Live, Menu, Notify, Open, ShowOutcome, Tint, Toggle,
};

/// How many steps can be undone.
const UNDO_KEPT: usize = 100;

/// The kinds of item a user picks from: the four ways of opening something are kinds of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Command,
    Url,
    Path,
    App,
    Copy,
    Toggle,
    Submenu,
    Separator,
}

impl Choice {
    pub const ALL: [Self; 8] = [
        Self::Command,
        Self::Url,
        Self::Path,
        Self::App,
        Self::Copy,
        Self::Toggle,
        Self::Submenu,
        Self::Separator,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Command => "Command",
            Self::Url => "Web page",
            Self::Path => "File or folder",
            Self::App => "Application",
            Self::Copy => "Copy text",
            Self::Toggle => "Toggle",
            Self::Submenu => "Submenu",
            Self::Separator => "Separator",
        }
    }

    pub fn of(kind: &Kind) -> Self {
        match kind {
            Kind::Command(_) => Self::Command,
            Kind::Open(Open::Url(_)) => Self::Url,
            Kind::Open(Open::Path(_)) => Self::Path,
            Kind::Open(Open::App(_)) => Self::App,
            Kind::Open(Open::Copy(_)) => Self::Copy,
            Kind::Toggle(_) => Self::Toggle,
            Kind::Submenu { .. } => Self::Submenu,
            Kind::Separator => Self::Separator,
        }
    }

    /// A new item of this kind, for the user to fill in.
    pub fn item(self) -> Item {
        match self {
            Self::Command => Item::command("New command", ""),
            Self::Url => Item::open("New page", Open::Url("https://".into())),
            Self::Path => Item::open("New folder", Open::Path("~".into())),
            Self::App => Item::open("New application", Open::App(String::new())),
            Self::Copy => Item::open("Copy text", Open::Copy(String::new())),
            Self::Toggle => Item::toggle(
                "New toggle",
                Toggle {
                    on: String::new(),
                    off: String::new(),
                    state: ToggleState::Remember,
                },
            ),
            Self::Submenu => Item::submenu("New submenu", Vec::new()),
            Self::Separator => Item::separator(""),
        }
    }

    /// `kind` as this kind, keeping what the two have in common, or `None` for a submenu with
    /// items, which would lose them.
    pub fn convert(self, kind: &Kind) -> Option<Kind> {
        if matches!(kind, Kind::Submenu { items, .. } if !items.is_empty()) && self != Self::Submenu
        {
            return None;
        }
        if Self::of(kind) == self {
            return Some(kind.clone());
        }
        let text = match kind {
            Kind::Command(command) => command.run.clone(),
            Kind::Open(Open::Url(text) | Open::Path(text) | Open::App(text) | Open::Copy(text)) => {
                text.clone()
            }
            Kind::Toggle(toggle) => toggle.on.clone(),
            Kind::Submenu { .. } | Kind::Separator => String::new(),
        };
        Some(match self {
            Self::Command => Kind::Command(Command {
                run: text,
                ..Command::default()
            }),
            Self::Url => Kind::Open(Open::Url(text)),
            Self::Path => Kind::Open(Open::Path(text)),
            Self::App => Kind::Open(Open::App(text)),
            Self::Copy => Kind::Open(Open::Copy(text)),
            Self::Toggle => Kind::Toggle(Toggle {
                on: text,
                off: String::new(),
                state: ToggleState::Remember,
            }),
            Self::Submenu => Kind::Submenu {
                items: Vec::new(),
                inline: false,
            },
            Self::Separator => Kind::Separator,
        })
    }
}

/// A text field of the selected item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    Label,
    Icon,
    Tooltip,
    Run,
    Cwd,
    /// The shell a command runs with, when not the one in the settings.
    Shell,
    Timeout,
    /// The address, path, application or text an item opens.
    Target,
    On,
    Off,
    Check,
    CheckEvery,
    Live,
    LiveEvery,
    EnvKey(usize),
    EnvValue(usize),
}

/// A change to the selected item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Text(Text, String),
    Kind(Choice),
    Icon(Option<Icon>),
    Tint(Option<Tint>),
    Notify(Notify),
    Outcome(ShowOutcome),
    Terminal(bool),
    Hold(bool),
    Confirm(bool),
    Inline(bool),
    Hidden(bool),
    /// A toggle asks a command whether it is on, rather than remembering.
    Checked(bool),
    /// The label comes from a command.
    Labelled(bool),
    AddEnv,
    RemoveEnv(usize),
}

#[derive(Debug, Clone)]
struct Snapshot {
    menu: Menu,
    selected: Option<Path>,
}

#[derive(Debug, Clone)]
pub struct Draft {
    pub menu: Menu,
    /// The menu as it is in the file.
    saved: Menu,
    pub selected: Option<Path>,
    /// The selected command's variables, as rows, so a row being typed stays where it is.
    pub env: Vec<(String, String)>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The field last typed in, whose further typing undoes in one step with it.
    typing: Option<(Path, Text)>,
}

impl Draft {
    pub fn new(menu: Menu) -> Self {
        let mut draft = Self {
            saved: menu.clone(),
            menu,
            selected: None,
            env: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            typing: None,
        };
        draft.select(draft.first());
        draft
    }

    fn first(&self) -> Option<Path> {
        (!self.menu.items.is_empty()).then(|| vec![0])
    }

    /// Whether the menu differs from the file.
    pub fn dirty(&self) -> bool {
        self.menu != self.saved
    }

    /// Takes the menu as what the file now holds.
    pub fn mark_saved(&mut self) {
        self.saved = self.menu.clone();
    }

    /// Starts again from `menu`, as the file now holds it: nothing to undo.
    pub fn reload(&mut self, menu: Menu) {
        let selected = self.selected.clone();
        *self = Self::new(menu);
        if selected
            .as_ref()
            .is_some_and(|path| self.get(path).is_some())
        {
            self.select(selected);
        }
    }

    /// Puts `menu` in place of the one being edited, which can be undone.
    pub fn replace(&mut self, menu: Menu) {
        self.edit(|draft| {
            draft.menu = menu;
            draft.selected = draft.first();
        });
    }

    fn get(&self, path: &[usize]) -> Option<&Item> {
        tree::get(&self.menu.items, path)
    }

    pub fn selected_item(&self) -> Option<&Item> {
        self.selected.as_ref().and_then(|path| self.get(path))
    }

    fn selected_mut(&mut self) -> Option<&mut Item> {
        let path = self.selected.clone()?;
        tree::get_mut(&mut self.menu.items, &path)
    }

    pub fn select(&mut self, path: Option<Path>) {
        self.selected = path.filter(|path| self.get(path).is_some());
        self.typing = None;
        self.load_env();
    }

    fn load_env(&mut self) {
        self.env = match self.selected_item().map(|item| &item.kind) {
            Some(Kind::Command(command)) => command
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            _ => Vec::new(),
        };
    }

    /// Every item with where it is, in the order the tree shows them.
    pub fn rows(&self) -> Vec<(Path, &Item)> {
        fn walk<'a>(items: &'a [Item], at: &[usize], out: &mut Vec<(Path, &'a Item)>) {
            for (index, item) in items.iter().enumerate() {
                let mut path = at.to_vec();
                path.push(index);
                out.push((path.clone(), item));
                if let Some(children) = item.children() {
                    walk(children, &path, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.menu.items, &[], &mut out);
        out
    }

    /// Selects the row above or below the selected one.
    pub fn step(&mut self, down: bool) {
        let rows: Vec<Path> = self.rows().into_iter().map(|(path, _)| path).collect();
        let at = self
            .selected
            .as_ref()
            .and_then(|selected| rows.iter().position(|path| path == selected));
        let next = match (at, down) {
            (None, _) => rows.first(),
            (Some(at), true) => rows.get(at + 1),
            (Some(at), false) => at.checked_sub(1).and_then(|at| rows.get(at)),
        };
        if let Some(next) = next.cloned() {
            self.select(Some(next));
        }
    }

    /// Runs `change` as one step that can be undone, if it changed the menu.
    fn edit(&mut self, change: impl FnOnce(&mut Self)) {
        let before = Snapshot {
            menu: self.menu.clone(),
            selected: self.selected.clone(),
        };
        change(self);
        self.typing = None;
        self.load_env();
        if self.menu != before.menu {
            self.push(before);
        }
    }

    fn push(&mut self, before: Snapshot) {
        self.undo.push(before);
        if self.undo.len() > UNDO_KEPT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(snapshot) = self.undo.pop() {
            let now = self.swap(snapshot);
            self.redo.push(now);
        }
    }

    pub fn redo(&mut self) {
        if let Some(snapshot) = self.redo.pop() {
            let now = self.swap(snapshot);
            self.undo.push(now);
        }
    }

    fn swap(&mut self, snapshot: Snapshot) -> Snapshot {
        let now = Snapshot {
            menu: std::mem::replace(&mut self.menu, snapshot.menu),
            selected: self.selected.clone(),
        };
        self.select(snapshot.selected);
        now
    }

    /// Adds a new item of `choice` after the selected one, or into it when it is a submenu.
    pub fn add(&mut self, choice: Choice) {
        self.edit(|draft| {
            let path = tree::insert(
                &mut draft.menu.items,
                draft.selected.as_deref(),
                choice.item(),
            );
            draft.selected = Some(path);
        });
    }

    pub fn remove(&mut self) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        self.edit(|draft| {
            if tree::remove(&mut draft.menu.items, &path).is_none() {
                return;
            }
            draft.selected = neighbour(&draft.menu.items, &path);
        });
    }

    pub fn duplicate(&mut self) {
        self.structural(tree::duplicate);
    }

    pub fn shift(&mut self, down: bool) {
        self.structural(|items, path| tree::shift(items, path, down));
    }

    pub fn indent(&mut self) {
        self.structural(tree::indent);
    }

    pub fn outdent(&mut self) {
        self.structural(tree::outdent);
    }

    fn structural(&mut self, change: impl FnOnce(&mut Vec<Item>, &[usize]) -> Option<Path>) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        self.edit(|draft| {
            if let Some(moved) = change(&mut draft.menu.items, &path) {
                draft.selected = Some(moved);
            }
        });
    }

    /// Changes the selected item. Typing on in the same field undoes in one step.
    pub fn change(&mut self, change: Change) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let (field, text) = match change {
            Change::Text(field, text) => (field, text),
            Change::AddEnv => return self.add_env(),
            Change::RemoveEnv(row) => return self.edit(|draft| draft.remove_env(row)),
            change => return self.edit(|draft| draft.apply(change)),
        };
        let before = Snapshot {
            menu: self.menu.clone(),
            selected: self.selected.clone(),
        };
        self.text(field, text);
        if self.menu != before.menu && self.typing.as_ref() != Some(&(path.clone(), field)) {
            self.push(before);
        }
        self.typing = Some((path, field));
    }

    fn apply(&mut self, change: Change) {
        let Some(item) = self.selected_mut() else {
            return;
        };
        match change {
            Change::Text(..) | Change::AddEnv | Change::RemoveEnv(_) => {}
            Change::Kind(choice) => {
                if let Some(kind) = choice.convert(&item.kind) {
                    item.kind = kind;
                }
            }
            Change::Icon(icon) => item.icon = icon,
            Change::Tint(tint) => item.tint = tint,
            Change::Hidden(hidden) => item.hidden = hidden,
            Change::Labelled(on) => {
                item.live = on.then(|| Live {
                    command: String::new(),
                    every: DEFAULT_EVERY,
                });
            }
            Change::Inline(on) => {
                if let Kind::Submenu { inline, .. } = &mut item.kind {
                    *inline = on;
                }
            }
            Change::Checked(on) => {
                if let Kind::Toggle(toggle) = &mut item.kind {
                    toggle.state = if on {
                        ToggleState::Check {
                            command: String::new(),
                            every: DEFAULT_EVERY,
                        }
                    } else {
                        ToggleState::Remember
                    };
                }
            }
            Change::Notify(_)
            | Change::Outcome(_)
            | Change::Terminal(_)
            | Change::Hold(_)
            | Change::Confirm(_) => {
                let Kind::Command(command) = &mut item.kind else {
                    return;
                };
                match change {
                    Change::Notify(notify) => command.notify = notify,
                    Change::Outcome(outcome) => command.outcome = outcome,
                    Change::Terminal(on) => {
                        command.terminal = on;
                        command.hold &= on;
                    }
                    Change::Hold(on) => command.hold = on,
                    Change::Confirm(on) => command.confirm = on,
                    _ => {}
                }
            }
        }
    }

    fn remove_env(&mut self, row: usize) {
        if row < self.env.len() {
            self.env.remove(row);
        }
        let env = env_map(&self.env);
        if let Some(Kind::Command(command)) = self.selected_mut().map(|item| &mut item.kind) {
            command.env = env;
        }
    }

    /// Adds an empty row for a variable to the selected command.
    pub fn add_env(&mut self) {
        if matches!(
            self.selected_item().map(|item| &item.kind),
            Some(Kind::Command(_))
        ) {
            self.env.push((String::new(), String::new()));
        }
    }

    fn text(&mut self, field: Text, text: String) {
        if let Text::EnvKey(row) | Text::EnvValue(row) = field {
            let Some((key, value)) = self.env.get_mut(row) else {
                return;
            };
            if field == Text::EnvKey(row) {
                text.trim().clone_into(key);
            } else {
                *value = text;
            }
            let env = env_map(&self.env);
            if let Some(Kind::Command(command)) = self.selected_mut().map(|item| &mut item.kind) {
                command.env = env;
            }
            return;
        }
        let Some(item) = self.selected_mut() else {
            return;
        };
        let optional = |text: String| (!text.trim().is_empty()).then_some(text);
        match (field, &mut item.kind) {
            (Text::Label, _) => {
                // A remembered toggle keeps its state under its ID, which would follow the label.
                if matches!(&item.kind, Kind::Toggle(toggle) if toggle.state == ToggleState::Remember)
                    && !item.id_given
                    && !item.id.is_empty()
                {
                    item.id_given = true;
                }
                item.label = text;
            }
            (Text::Icon, _) => item.icon = Icon::parse(&text),
            (Text::Tooltip, _) => item.tooltip = optional(text),
            (Text::Live, _) => {
                if let Some(live) = &mut item.live {
                    live.command = text;
                }
            }
            (Text::LiveEvery, _) => {
                if let (Some(live), Ok(every)) = (&mut item.live, seconds(&text)) {
                    live.every = every.unwrap_or(0);
                }
            }
            (Text::Run, Kind::Command(command)) => command.run = text,
            (Text::Cwd, Kind::Command(command)) => command.cwd = optional(text),
            (Text::Shell, Kind::Command(command)) => command.shell = optional(text),
            (Text::Timeout, Kind::Command(command)) => {
                if let Ok(timeout) = seconds(&text) {
                    command.timeout = timeout;
                }
            }
            (
                Text::Target,
                Kind::Open(
                    Open::Url(target) | Open::Path(target) | Open::App(target) | Open::Copy(target),
                ),
            ) => *target = text,
            (Text::On, Kind::Toggle(toggle)) => toggle.on = text,
            (Text::Off, Kind::Toggle(toggle)) => toggle.off = text,
            (Text::Check, Kind::Toggle(toggle)) => {
                if let ToggleState::Check { command, .. } = &mut toggle.state {
                    *command = text;
                }
            }
            (Text::CheckEvery, Kind::Toggle(toggle)) => {
                if let (ToggleState::Check { every, .. }, Some(given)) =
                    (&mut toggle.state, seconds(&text).ok())
                {
                    *every = given.unwrap_or(0);
                }
            }
            _ => {}
        }
    }

    /// The menu as it is saved: an interval left empty is the default one, as its field says.
    pub fn to_save(&self) -> Menu {
        fn fill(items: &mut [Item]) {
            for item in items {
                if let Some(live) = &mut item.live
                    && live.every == 0
                {
                    live.every = DEFAULT_EVERY;
                }
                if let Kind::Toggle(Toggle {
                    state: ToggleState::Check { every, .. },
                    ..
                }) = &mut item.kind
                    && *every == 0
                {
                    *every = DEFAULT_EVERY;
                }
                if let Some(children) = item.children_mut() {
                    fill(children);
                }
            }
        }
        let mut menu = self.menu.clone();
        fill(&mut menu.items);
        menu
    }

    /// What is wrong with the menu, so it cannot be saved, or else what the file will warn of.
    pub fn check(&self) -> Result<Vec<String>, String> {
        file::parse(&file::to_text(&self.to_save()))
            .map(|loaded| loaded.warnings)
            .map_err(|error| error.to_string())
    }
}

/// Where the selection goes once the item at `path` is gone: the one now in its place, the one
/// before it, or the submenu it was in.
fn neighbour(items: &[Item], path: &[usize]) -> Option<Path> {
    let (last, parent) = path.split_last()?;
    let siblings = if parent.is_empty() {
        items.len()
    } else {
        tree::get(items, parent)?.children()?.len()
    };
    let mut at = parent.to_vec();
    if *last < siblings {
        at.push(*last);
    } else if let Some(before) = last.checked_sub(1) {
        at.push(before);
    } else if parent.is_empty() {
        return None;
    }
    Some(at)
}

fn env_map(rows: &[(String, String)]) -> std::collections::BTreeMap<String, String> {
    rows.iter()
        .filter(|(key, _)| !key.is_empty())
        .cloned()
        .collect()
}

/// Seconds as typed: only digits count. `Ok(None)` for nothing, an error for a number too big.
fn seconds(text: &str) -> Result<Option<u64>, std::num::ParseIntError> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        Ok(None)
    } else {
        digits.parse().map(Some)
    }
}

/// A number of seconds as a field shows it: nothing for none.
pub fn seconds_text(seconds: Option<u64>) -> String {
    seconds
        .filter(|seconds| *seconds > 0)
        .map(|seconds| seconds.to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
