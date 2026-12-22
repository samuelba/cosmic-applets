//! The menu's file: TOML that people write by hand and the editor saves.
//!
//! Each item is a table with a label and one of `run`, `open`, `toggle`, `items` or
//! `separator`, which says what it is. A mistake is told with its line, or with the labels on the
//! way to the item; a key the applet does not know is a warning and is left out.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::menu::{
    Command, DEFAULT_EVERY, Icon, Item, Kind, Live, Menu, Notify, Open, ShowOutcome, Tint, Toggle,
    ToggleState,
};

/// The folder under the config folder, and the file in it.
pub const FOLDER: &str = "cosmic-command-applet";
pub const FILE: &str = "menu.toml";
const HEADER: &str = "# The menu of the COSMIC command applet. It reloads when this file changes.\n\
# Each [[item]] has a label and one of: run, open, toggle, items or separator.\n\
# See https://github.com/samuelba/cosmic-applets/tree/main/cosmic-command-applet\n\n";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    #[error("Cannot read {path}: {message}")]
    Read { path: String, message: String },
    #[error("Line {line}, column {column}: {message}")]
    Parse {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{item}: {message}")]
    Invalid { item: String, message: String },
    #[error("Cannot save {path}: {message}")]
    Write { path: String, message: String },
}

/// A menu read from its file, with what was wrong but did not stop it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub menu: Menu,
    pub warnings: Vec<String>,
}

/// `~/.config/cosmic-command-applet/menu.toml`.
pub fn default_path() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.config_dir().join(FOLDER).join(FILE))
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RawMenu {
    #[serde(default, rename = "item", skip_serializing_if = "Vec::is_empty")]
    items: Vec<RawItem>,
    #[serde(flatten, skip_serializing)]
    extra: BTreeMap<String, toml::Value>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
struct RawItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tint: Option<Tint>,
    #[serde(default, skip_serializing_if = "is_false")]
    hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tooltip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    separator: Option<RawSeparator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shell: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    terminal: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    hold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    confirm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeout: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notify: Option<Notify>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outcome: Option<ShowOutcome>,
    #[serde(default, skip_serializing_if = "is_false")]
    inline: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open: Option<RawOpen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    toggle: Option<RawToggle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live: Option<RawLive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    items: Option<Vec<RawItem>>,
    #[serde(flatten, skip_serializing)]
    extra: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum RawSeparator {
    Plain(bool),
    Label(String),
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RawOpen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<String>,
    #[serde(flatten, skip_serializing)]
    extra: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RawToggle {
    #[serde(default)]
    on: String,
    #[serde(default)]
    off: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every: Option<u64>,
    #[serde(flatten, skip_serializing)]
    extra: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RawLive {
    #[serde(default)]
    command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every: Option<u64>,
    #[serde(flatten, skip_serializing)]
    extra: BTreeMap<String, toml::Value>,
}

/// The 1-based line and column of a byte offset in `text`.
fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

pub fn parse(text: &str) -> Result<Loaded, FileError> {
    let raw: RawMenu = toml::from_str(text).map_err(|error| {
        let (line, column) = error
            .span()
            .map_or((1, 1), |span| line_column(text, span.start));
        FileError::Parse {
            line,
            column,
            message: error.message().trim().to_owned(),
        }
    })?;
    let mut warnings = Vec::new();
    for key in raw.extra.keys() {
        warnings.push(format!("The key “{key}” is not known and is left out."));
    }
    let mut checker = Checker {
        warnings: &mut warnings,
    };
    let items = checker.items(raw.items, &[])?;
    let mut menu = Menu { items };
    menu.assign_ids();
    let mut seen = Vec::new();
    for item in menu.walk() {
        if item.id_given {
            if seen.contains(&item.id.as_str()) {
                return Err(FileError::Invalid {
                    item: item.label.clone(),
                    message: format!("the ID “{}” is used twice", item.id),
                });
            }
            seen.push(&item.id);
        }
    }
    Ok(Loaded { menu, warnings })
}

struct Checker<'a> {
    warnings: &'a mut Vec<String>,
}

fn where_(path: &[String]) -> String {
    path.join(" › ")
}

impl Checker<'_> {
    fn items(&mut self, raws: Vec<RawItem>, path: &[String]) -> Result<Vec<Item>, FileError> {
        let mut items = Vec::new();
        for (index, raw) in raws.into_iter().enumerate() {
            let name = raw
                .label
                .clone()
                .filter(|label| !label.trim().is_empty())
                .unwrap_or_else(|| format!("Item {}", index + 1));
            let mut path = path.to_vec();
            path.push(name);
            items.push(self.item(raw, &path)?);
        }
        Ok(items)
    }

    fn warn(&mut self, path: &[String], message: impl Into<String>) {
        self.warnings
            .push(format!("{}: {}", where_(path), message.into()));
    }

    fn extra(&mut self, path: &[String], extra: &BTreeMap<String, toml::Value>, within: &str) {
        for key in extra.keys() {
            self.warn(
                path,
                format!("the key “{within}{key}” is not known and is left out"),
            );
        }
    }

    #[allow(clippy::too_many_lines)]
    fn item(&mut self, raw: RawItem, path: &[String]) -> Result<Item, FileError> {
        let invalid = |message: &str| FileError::Invalid {
            item: where_(path),
            message: message.to_owned(),
        };
        self.extra(path, &raw.extra, "");
        let kinds: Vec<&str> = [
            ("run", raw.run.is_some()),
            ("open", raw.open.is_some()),
            ("toggle", raw.toggle.is_some()),
            ("items", raw.items.is_some()),
            ("separator", raw.separator.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, given)| given.then_some(name))
        .collect();
        match kinds.len() {
            0 => {
                return Err(invalid(
                    "give it one of run, open, toggle, items or separator",
                ));
            }
            1 => {}
            _ => {
                return Err(invalid(&format!(
                    "it can only be one thing, but it has {}",
                    kinds.join(" and ")
                )));
            }
        }
        let is_command = raw.run.is_some();
        if !is_command {
            let only_commands = [
                ("cwd", raw.cwd.is_some()),
                ("shell", raw.shell.is_some()),
                ("env", !raw.env.is_empty()),
                ("terminal", raw.terminal),
                ("hold", raw.hold),
                ("confirm", raw.confirm),
                ("timeout", raw.timeout.is_some()),
                ("notify", raw.notify.is_some()),
                ("outcome", raw.outcome.is_some()),
            ];
            for (key, given) in only_commands {
                if given {
                    self.warn(path, format!("“{key}” is only for commands"));
                }
            }
        }
        if raw.inline && raw.items.is_none() {
            self.warn(path, "“inline” is only for submenus");
        }
        let label = raw.label.unwrap_or_default().trim().to_owned();
        let kind = if let Some(run) = raw.run {
            if run.trim().is_empty() {
                return Err(invalid("“run” is empty"));
            }
            if raw.hold && !raw.terminal {
                self.warn(path, "“hold” is only for commands that run in a terminal");
            }
            if raw.timeout == Some(0) {
                return Err(invalid("“timeout” is in seconds and more than 0"));
            }
            Kind::Command(Command {
                run,
                cwd: raw.cwd.filter(|cwd| !cwd.trim().is_empty()),
                shell: raw
                    .shell
                    .map(|shell| shell.trim().to_owned())
                    .filter(|shell| !shell.is_empty()),
                env: raw.env,
                terminal: raw.terminal,
                hold: raw.hold,
                confirm: raw.confirm,
                timeout: raw.timeout,
                notify: raw.notify.unwrap_or_default(),
                outcome: raw.outcome.unwrap_or_default(),
            })
        } else if let Some(open) = raw.open {
            self.extra(path, &open.extra, "open.");
            let targets: Vec<Open> = [
                open.url.map(Open::Url),
                open.path.map(Open::Path),
                open.app.map(Open::App),
                open.copy.map(Open::Copy),
            ]
            .into_iter()
            .flatten()
            .collect();
            let [target] = <[Open; 1]>::try_from(targets)
                .map_err(|_| invalid("“open” takes one of url, path, app or copy"))?;
            match &target {
                Open::Url(url) if !is_url(url) => {
                    return Err(invalid(
                        "the url starts with http://, https://, mailto: or another scheme",
                    ));
                }
                Open::Url(text) | Open::Path(text) | Open::App(text) if text.trim().is_empty() => {
                    return Err(invalid("what it opens is empty"));
                }
                _ => {}
            }
            Kind::Open(target)
        } else if let Some(toggle) = raw.toggle {
            self.extra(path, &toggle.extra, "toggle.");
            if toggle.on.trim().is_empty() || toggle.off.trim().is_empty() {
                return Err(invalid("a toggle needs both “on” and “off”"));
            }
            let state = if let Some(command) = toggle.check.filter(|check| !check.trim().is_empty())
            {
                ToggleState::Check {
                    command,
                    every: every(toggle.every).ok_or_else(|| invalid(EVERY))?,
                }
            } else {
                if toggle.every.is_some() {
                    self.warn(path, "“every” is only for toggles with a check");
                }
                ToggleState::Remember
            };
            Kind::Toggle(Toggle {
                on: toggle.on,
                off: toggle.off,
                state,
            })
        } else if let Some(items) = raw.items {
            Kind::Submenu {
                items: self.items(items, path)?,
                inline: raw.inline,
            }
        } else {
            Kind::Separator
        };
        let label = match (&kind, raw.separator) {
            (Kind::Separator, Some(RawSeparator::Label(heading))) => heading.trim().to_owned(),
            (Kind::Separator, _) => label,
            (_, _) if label.is_empty() => return Err(invalid("it needs a label")),
            _ => label,
        };
        let live = match raw.live {
            Some(live) if !kind_can_be_live(&kind) => {
                self.warn(path, "“live” is not for separators and submenus");
                drop(live);
                None
            }
            Some(live) => {
                self.extra(path, &live.extra, "live.");
                if live.command.trim().is_empty() {
                    return Err(invalid("“live” needs a command"));
                }
                Some(Live {
                    command: live.command,
                    every: every(live.every).ok_or_else(|| invalid(EVERY))?,
                })
            }
            None => None,
        };
        let id = raw
            .id
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty());
        Ok(Item {
            id_given: id.is_some(),
            id: id.unwrap_or_default(),
            label,
            icon: raw.icon.as_deref().and_then(Icon::parse),
            tint: raw.tint,
            hidden: raw.hidden,
            tooltip: raw.tooltip.filter(|tooltip| !tooltip.trim().is_empty()),
            live,
            kind,
        })
    }
}

const EVERY: &str = "“every” is in seconds and more than 0";

fn every(given: Option<u64>) -> Option<u64> {
    match given {
        None => Some(DEFAULT_EVERY),
        Some(0) => None,
        Some(every) => Some(every),
    }
}

fn kind_can_be_live(kind: &Kind) -> bool {
    !matches!(kind, Kind::Separator | Kind::Submenu { .. })
}

/// Whether `url` names its scheme, as `https://…` or `mailto:…` do.
pub fn is_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    !rest.is_empty()
        && scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn raw_items(items: &[Item]) -> Vec<RawItem> {
    items.iter().map(raw_item).collect()
}

fn raw_item(item: &Item) -> RawItem {
    let mut raw = RawItem {
        id: item.id_given.then(|| item.id.clone()),
        label: (!item.label.is_empty() && !item.is_separator()).then(|| item.label.clone()),
        icon: item.icon.as_ref().map(|icon| icon.as_str().to_owned()),
        tint: item.tint,
        hidden: item.hidden,
        tooltip: item.tooltip.clone(),
        live: item.live.as_ref().map(|live| RawLive {
            command: live.command.clone(),
            every: (live.every != DEFAULT_EVERY).then_some(live.every),
            extra: BTreeMap::new(),
        }),
        ..RawItem::default()
    };
    match &item.kind {
        Kind::Command(command) => {
            raw.run = Some(command.run.clone());
            raw.cwd.clone_from(&command.cwd);
            raw.shell.clone_from(&command.shell);
            raw.env.clone_from(&command.env);
            raw.terminal = command.terminal;
            raw.hold = command.hold;
            raw.confirm = command.confirm;
            raw.timeout = command.timeout;
            raw.notify = (command.notify != Notify::default()).then_some(command.notify);
            raw.outcome = (command.outcome != ShowOutcome::default()).then_some(command.outcome);
        }
        Kind::Open(open) => {
            let mut target = RawOpen::default();
            match open {
                Open::Url(url) => target.url = Some(url.clone()),
                Open::Path(path) => target.path = Some(path.clone()),
                Open::App(app) => target.app = Some(app.clone()),
                Open::Copy(text) => target.copy = Some(text.clone()),
            }
            raw.open = Some(target);
        }
        Kind::Toggle(toggle) => {
            let (check, every) = match &toggle.state {
                ToggleState::Check { command, every } => (
                    Some(command.clone()),
                    (*every != DEFAULT_EVERY).then_some(*every),
                ),
                ToggleState::Remember => (None, None),
            };
            raw.toggle = Some(RawToggle {
                on: toggle.on.clone(),
                off: toggle.off.clone(),
                check,
                every,
                extra: BTreeMap::new(),
            });
        }
        Kind::Submenu { items, inline } => {
            raw.items = Some(raw_items(items));
            raw.inline = *inline;
        }
        Kind::Separator => {
            raw.separator = Some(if item.label.is_empty() {
                RawSeparator::Plain(true)
            } else {
                RawSeparator::Label(item.label.clone())
            });
        }
    }
    raw
}

/// The file's text for `menu`.
pub fn to_text(menu: &Menu) -> String {
    let raw = RawMenu {
        items: raw_items(&menu.items),
        extra: BTreeMap::new(),
    };
    match toml::to_string_pretty(&raw) {
        Ok(text) => format!("{HEADER}{}", inline_small_tables(&text)),
        Err(error) => {
            // Nothing in the menu's types can fail to serialize; say so loudly if it does.
            tracing::error!(%error, "cannot write the menu as TOML");
            HEADER.to_owned()
        }
    }
}

/// `open`, `toggle`, `live` and `env` as inline tables, `open = { path = "~" }`, which read
/// better by hand than tables of their own.
fn inline_small_tables(text: &str) -> String {
    fn items(array: &mut toml_edit::ArrayOfTables) {
        for table in array.iter_mut() {
            for key in ["env", "open", "toggle", "live"] {
                let inline = table
                    .get_mut(key)
                    .and_then(|item| item.as_table().cloned())
                    .map(toml_edit::Table::into_inline_table);
                if let Some(inline) = inline {
                    table.insert(key, toml_edit::value(inline));
                }
            }
            if let Some(children) = table
                .get_mut("items")
                .and_then(toml_edit::Item::as_array_of_tables_mut)
            {
                items(children);
            }
        }
    }
    let Ok(mut document) = text.parse::<toml_edit::DocumentMut>() else {
        return text.to_owned();
    };
    if let Some(array) = document
        .get_mut("item")
        .and_then(toml_edit::Item::as_array_of_tables_mut)
    {
        items(array);
    }
    document.to_string()
}

pub fn load(path: &Path) -> Result<Loaded, FileError> {
    let text = std::fs::read_to_string(path).map_err(|error| FileError::Read {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    parse(&text)
}

/// The menu in `path`, after writing the starter menu there when there is no file yet.
pub fn load_or_create(path: &Path) -> Result<Loaded, FileError> {
    if !path.exists() {
        save(path, &Menu::starter())?;
    }
    load(path)
}

/// Writes `menu` to `path` in one step, keeping the file it replaces as `menu.toml.bak`.
pub fn save(path: &Path, menu: &Menu) -> Result<(), FileError> {
    write(path, &to_text(menu))
}

/// Writes `text` to `path` in one step, keeping the file it replaces as `<file>.bak`.
pub fn write(path: &Path, text: &str) -> Result<(), FileError> {
    let failed = |error: std::io::Error| FileError::Write {
        path: path.display().to_string(),
        message: error.to_string(),
    };
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(folder).map_err(failed)?;
    let name = path.file_name().map_or_else(
        || FILE.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let temporary = folder.join(format!(".{name}.new"));
    let mut file = std::fs::File::create(&temporary).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(failed)?;
    file.sync_all().map_err(failed)?;
    drop(file);
    if path.exists() {
        std::fs::copy(path, folder.join(format!("{name}.bak"))).map_err(failed)?;
    }
    std::fs::rename(&temporary, path).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
[[item]]
label = "Projects"
icon = "folder-symbolic"
open = { path = "~/projects" }

[[item]]
label = "System"
icon = "applications-system-symbolic"
[[item.items]]
label = "Update"
run = "sudo apt update && sudo apt upgrade"
terminal = true
hold = true
[[item.items]]
separator = "Power"
[[item.items]]
label = "Reboot"
run = "systemctl reboot"
confirm = true
tint = "destructive"
outcome = "never"

[[item]]
separator = true

[[item]]
label = "VPN"
toggle = { on = "nmcli c up work", off = "nmcli c down work", check = "nmcli -t c show --active | grep -q ^work:", every = 10 }
live = { command = "nmcli -t -f NAME c show --active | head -1" }
"#;

    #[test]
    fn the_example_reads() {
        let loaded = parse(EXAMPLE).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let menu = loaded.menu;
        assert_eq!(menu.items.len(), 4);
        assert_eq!(
            menu.items[0].kind,
            Kind::Open(Open::Path("~/projects".into()))
        );
        let system = menu.items[1].children().unwrap();
        let Kind::Command(update) = &system[0].kind else {
            panic!("not a command");
        };
        assert!(update.terminal && update.hold && !update.confirm);
        assert_eq!(system[1].label, "Power");
        assert!(system[1].is_separator());
        assert_eq!(system[2].tint, Some(Tint::Destructive));
        assert_eq!(system[2].id, "system/reboot");
        let Kind::Command(reboot) = &system[2].kind else {
            panic!("not a command");
        };
        assert_eq!(reboot.outcome, ShowOutcome::Never);
        assert_eq!(update.outcome, ShowOutcome::Always);
        assert!(menu.items[2].label.is_empty());
        let Kind::Toggle(vpn) = &menu.items[3].kind else {
            panic!("not a toggle");
        };
        assert!(matches!(vpn.state, ToggleState::Check { every: 10, .. }));
        assert_eq!(menu.items[3].live.as_ref().unwrap().every, DEFAULT_EVERY);
    }

    #[test]
    fn saving_and_reading_again_gives_the_same_menu() {
        for menu in [parse(EXAMPLE).unwrap().menu, Menu::starter()] {
            let text = to_text(&menu);
            assert!(text.starts_with("# The menu"));
            assert!(
                !text.contains("[item.open]") && !text.contains(".toggle]"),
                "{text}"
            );
            let again = parse(&text).unwrap();
            assert!(again.warnings.is_empty(), "{:?}", again.warnings);
            assert_eq!(again.menu, menu, "{text}");
        }
    }

    /// The example in the README is a menu as it should be.
    #[test]
    fn the_readme_example_is_read_without_warnings() {
        let readme = include_str!("../../../README.md");
        let example = readme
            .split("```toml\n")
            .nth(1)
            .and_then(|rest| rest.split("```").next())
            .unwrap();
        let loaded = parse(example).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let labels: Vec<&str> = loaded
            .menu
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Projects",
                "Deploy to staging",
                "Network",
                "VPN",
                "System",
                "Bookmarks"
            ]
        );
        let kinds: Vec<&str> = loaded
            .menu
            .walk()
            .iter()
            .map(|item| item.kind_name())
            .collect();
        assert_eq!(kinds.len(), 11, "{kinds:?}");
    }

    #[test]
    fn given_ids_are_kept_and_made_ones_left_out() {
        let menu = parse("[[item]]\nid = \"up\"\nlabel = \"Up\"\nrun = \"true\"\n[[item]]\nlabel = \"Down\"\nrun = \"false\"\n")
            .unwrap()
            .menu;
        assert!(menu.items[0].id_given);
        assert_eq!(menu.items[1].id, "down");
        let text = to_text(&menu);
        assert!(text.contains("id = \"up\""));
        assert!(!text.contains("id = \"down\""));
        let twice = parse(
            "[[item]]\nid = \"a\"\nlabel = \"A\"\nrun = \"x\"\n[[item]]\nid = \"a\"\nlabel = \"B\"\nrun = \"y\"\n",
        );
        assert!(matches!(twice, Err(FileError::Invalid { .. })));
    }

    #[test]
    fn a_broken_file_tells_where() {
        let error = parse("[[item]]\nlabel = \"A\"\nrun = \"x\n").unwrap_err();
        let FileError::Parse { line, .. } = error else {
            panic!("{error}");
        };
        assert_eq!(line, 3);
        assert_eq!(line_column("ab\ncd", 4), (2, 2));
        assert_eq!(line_column("", 9), (1, 1));
    }

    fn invalid(text: &str) -> String {
        match parse(text) {
            Err(FileError::Invalid { item, message }) => format!("{item}: {message}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn mistakes_name_the_item() {
        assert_eq!(
            invalid("[[item]]\nlabel = \"A\"\n"),
            "A: give it one of run, open, toggle, items or separator"
        );
        assert_eq!(
            invalid("[[item]]\nlabel = \"A\"\nrun = \"x\"\nopen = { url = \"https://a\" }\n"),
            "A: it can only be one thing, but it has run and open"
        );
        assert_eq!(
            invalid("[[item]]\nlabel = \"S\"\n[[item.items]]\nrun = \"x\"\n"),
            "S › Item 1: it needs a label"
        );
        assert!(invalid("[[item]]\nlabel = \"A\"\nrun = \" \"\n").ends_with("“run” is empty"));
        assert!(invalid("[[item]]\nlabel = \"A\"\nrun = \"x\"\ntimeout = 0\n").contains("timeout"));
        assert!(
            invalid("[[item]]\nlabel = \"A\"\nopen = { url = \"a\", path = \"b\" }\n")
                .contains("one of")
        );
        assert!(invalid("[[item]]\nlabel = \"A\"\nopen = {}\n").contains("one of"));
        assert!(
            invalid("[[item]]\nlabel = \"A\"\nopen = { url = \"example.org\" }\n")
                .contains("scheme")
        );
        assert!(invalid("[[item]]\nlabel = \"A\"\nopen = { path = \" \" }\n").contains("empty"));
        assert!(invalid("[[item]]\nlabel = \"A\"\ntoggle = { on = \"x\" }\n").contains("both"));
        assert!(invalid("[[item]]\nlabel = \"A\"\ntoggle = { on = \"x\", off = \"y\", check = \"z\", every = 0 }\n").contains("every"));
        assert!(
            invalid("[[item]]\nlabel = \"A\"\nrun = \"x\"\nlive = { command = \"\" }\n")
                .contains("live")
        );
        assert!(
            invalid(
                "[[item]]\nlabel = \"A\"\nrun = \"x\"\nlive = { command = \"d\", every = 0 }\n"
            )
            .contains("every")
        );
    }

    #[test]
    fn a_command_can_have_a_shell_of_its_own() {
        let loaded = parse(
            "[[item]]\nlabel = \"A\"\nrun = \"f\"\nshell = \" bash -ic \"\n\
             [[item]]\nlabel = \"B\"\nrun = \"g\"\nshell = \"  \"\n\
             [[item]]\nlabel = \"C\"\nopen = { copy = \"t\" }\nshell = \"bash -ic\"\n",
        )
        .unwrap();
        let shells: Vec<Option<&str>> = loaded
            .menu
            .items
            .iter()
            .map(|item| match &item.kind {
                Kind::Command(command) => command.shell.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(shells, [Some("bash -ic"), None, None]);
        assert_eq!(loaded.warnings, ["C: “shell” is only for commands"]);
        let text = to_text(&loaded.menu);
        assert_eq!(text.matches("shell = \"bash -ic\"").count(), 1, "{text}");
        assert_eq!(parse(&text).unwrap().menu, loaded.menu);
    }

    #[test]
    fn what_is_not_known_is_a_warning() {
        let loaded = parse(
            "colour = 1\n[[item]]\nlabel = \"A\"\nopen = { copy = \"t\", x = 1 }\nterminal = true\ninline = true\ncolour = 2\nlive = { command = \"date\", y = 2 }\n\
             [[item]]\nlabel = \"T\"\ntoggle = { on = \"a\", off = \"b\", every = 3 }\n\
             [[item]]\nlabel = \"S\"\nitems = []\nlive = { command = \"x\" }\n\
             [[item]]\nlabel = \"H\"\nrun = \"x\"\nhold = true\n\
             [[item]]\nlabel = \"O\"\nopen = { copy = \"t\" }\noutcome = \"never\"\n",
        )
        .unwrap();
        let warnings = loaded.warnings.join("\n");
        for expected in [
            "“colour” is not known",
            "A: the key “colour” is not known",
            "A: the key “open.x”",
            "A: the key “live.y”",
            "A: “terminal” is only for commands",
            "A: “inline” is only for submenus",
            "T: “every” is only for toggles with a check",
            "S: “live” is not for separators and submenus",
            "H: “hold” is only for commands that run in a terminal",
            "O: “outcome” is only for commands",
        ] {
            assert!(warnings.contains(expected), "{expected} in {warnings}");
        }
        assert_eq!(
            loaded.menu.items[0].kind,
            Kind::Open(Open::Copy("t".into()))
        );
        assert!(loaded.menu.items[2].live.is_none());
    }

    #[test]
    fn urls_name_their_scheme() {
        assert!(is_url("https://example.org"));
        assert!(is_url("mailto:a@b.c"));
        assert!(is_url("vscode://file/x"));
        assert!(!is_url("example.org"));
        assert!(!is_url("https:"));
        assert!(!is_url("1http://x"));
        assert!(!is_url("ht tp://x"));
    }

    #[test]
    fn saving_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/menu.toml");
        let first = load_or_create(&path).unwrap();
        assert_eq!(first.menu, Menu::starter());
        let mut menu = first.menu.clone();
        menu.items.truncate(1);
        save(&path, &menu).unwrap();
        assert_eq!(load(&path).unwrap().menu, menu);
        let backup = load(&dir.path().join("sub/menu.toml.bak")).unwrap();
        assert_eq!(backup.menu, Menu::starter());
        assert!(!dir.path().join("sub/.menu.toml.new").exists());
        assert!(matches!(
            load(&dir.path().join("none.toml")),
            Err(FileError::Read { .. })
        ));
        assert!(matches!(
            write(&dir.path().join("sub/menu.toml/x"), ""),
            Err(FileError::Write { .. })
        ));
        assert!(
            default_path()
                .unwrap()
                .ends_with("cosmic-command-applet/menu.toml")
        );
    }
}
