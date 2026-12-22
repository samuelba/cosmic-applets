//! The menu: its items, what each one does, and how it looks.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How long a check or a live label may take before it is given up, in seconds.
pub const CHECK_TIMEOUT: u64 = 5;
/// How often a check or a live label runs again while it is shown, in seconds.
pub const DEFAULT_EVERY: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Menu {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What the applet knows the item by: the one the file gives, else one made from the labels
    /// of the item and the submenus it is in.
    pub id: String,
    /// Whether the file gave the ID, so saving keeps it there and leaves made ones out.
    pub id_given: bool,
    pub label: String,
    pub icon: Option<Icon>,
    pub tint: Option<Tint>,
    pub hidden: bool,
    pub tooltip: Option<String>,
    /// A command whose first line of output takes the label's place.
    pub live: Option<Live>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Command(Command),
    Open(Open),
    Toggle(Toggle),
    Submenu {
        items: Vec<Item>,
        /// Folds open in place rather than as a page of its own.
        inline: bool,
    },
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Command {
    /// The shell command.
    pub run: String,
    /// The folder it runs in; `~` is the home folder.
    pub cwd: Option<String>,
    /// The shell it runs with, and the arguments before the command, such as `bash -ic` for the
    /// functions and aliases of `~/.bashrc`. None for the one in the settings.
    pub shell: Option<String>,
    pub env: BTreeMap<String, String>,
    /// Runs in a terminal, where the user sees it and can answer it.
    pub terminal: bool,
    /// Keeps the terminal open once the command ends.
    pub hold: bool,
    /// Asks before it runs.
    pub confirm: bool,
    /// Seconds after which it is stopped.
    pub timeout: Option<u64>,
    pub notify: Notify,
    /// When its row tells how it went.
    pub outcome: ShowOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notify {
    /// When it fails.
    #[default]
    Error,
    /// When it fails or works.
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowOutcome {
    /// When it fails or works.
    #[default]
    Always,
    /// When it fails.
    Error,
    Never,
}

impl ShowOutcome {
    pub fn shows(self, ok: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Error => !ok,
            Self::Never => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    Url(String),
    /// A file or folder; `~` is the home folder.
    Path(String),
    /// An application, by the name of its desktop file without `.desktop`.
    App(String),
    /// Text to put on the clipboard.
    Copy(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toggle {
    pub on: String,
    pub off: String,
    pub state: ToggleState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToggleState {
    /// The toggle is on while this command exits with 0.
    Check { command: String, every: u64 },
    /// The toggle is as it was last switched.
    Remember,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    pub command: String,
    pub every: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Icon {
    /// An icon of the theme.
    Name(String),
    /// An image file; `~` is the home folder.
    File(String),
}

impl Icon {
    /// A path or a name, as the file has it.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            None
        } else if text.starts_with('/') || text.starts_with('~') {
            Some(Self::File(text.to_owned()))
        } else {
            Some(Self::Name(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Name(name) | Self::File(name) => name,
        }
    }

    /// The file, with `~` expanded, or none for a themed icon.
    pub fn path(&self) -> Option<PathBuf> {
        match self {
            Self::Name(_) => None,
            Self::File(file) => Some(expand_home(file)),
        }
    }
}

/// Which of the theme's colors the icon is painted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tint {
    Accent,
    Success,
    Warning,
    Destructive,
}

impl Tint {
    pub const ALL: [Self; 4] = [
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Destructive,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Accent => "Accent",
            Self::Success => "Green",
            Self::Warning => "Yellow",
            Self::Destructive => "Red",
        }
    }
}

/// `~` and `~/…` with the home folder in its place.
pub fn expand_home(path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(path),
    }
}

impl Item {
    fn new(label: &str, kind: Kind) -> Self {
        Self {
            id: String::new(),
            id_given: false,
            label: label.to_owned(),
            icon: None,
            tint: None,
            hidden: false,
            tooltip: None,
            live: None,
            kind,
        }
    }

    pub fn command(label: &str, run: &str) -> Self {
        Self::new(
            label,
            Kind::Command(Command {
                run: run.to_owned(),
                ..Command::default()
            }),
        )
    }

    pub fn open(label: &str, open: Open) -> Self {
        Self::new(label, Kind::Open(open))
    }

    pub fn toggle(label: &str, toggle: Toggle) -> Self {
        Self::new(label, Kind::Toggle(toggle))
    }

    pub fn submenu(label: &str, items: Vec<Self>) -> Self {
        Self::new(
            label,
            Kind::Submenu {
                items,
                inline: false,
            },
        )
    }

    /// A line, with a heading under it when `label` is not empty.
    pub fn separator(label: &str) -> Self {
        Self::new(label, Kind::Separator)
    }

    #[must_use]
    pub fn with_icon(mut self, icon: &str) -> Self {
        self.icon = Icon::parse(icon);
        self
    }

    pub fn is_separator(&self) -> bool {
        matches!(self.kind, Kind::Separator)
    }

    pub fn children(&self) -> Option<&[Self]> {
        match &self.kind {
            Kind::Submenu { items, .. } => Some(items),
            _ => None,
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Self>> {
        match &mut self.kind {
            Kind::Submenu { items, .. } => Some(items),
            _ => None,
        }
    }

    /// What kind of item it is, in a word for the user.
    pub fn kind_name(&self) -> &'static str {
        match &self.kind {
            Kind::Command(_) => "Command",
            Kind::Open(Open::Url(_)) => "Web page",
            Kind::Open(Open::Path(_)) => "File or folder",
            Kind::Open(Open::App(_)) => "Application",
            Kind::Open(Open::Copy(_)) => "Copy text",
            Kind::Toggle(_) => "Toggle",
            Kind::Submenu { .. } => "Submenu",
            Kind::Separator => "Separator",
        }
    }
}

impl Menu {
    /// Every item, in the order the menu shows them, with the submenus' after their own.
    pub fn walk(&self) -> Vec<&Item> {
        fn walk<'a>(items: &'a [Item], out: &mut Vec<&'a Item>) {
            for item in items {
                out.push(item);
                if let Some(children) = item.children() {
                    walk(children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.items, &mut out);
        out
    }

    pub fn find(&self, id: &str) -> Option<&Item> {
        self.walk().into_iter().find(|item| item.id == id)
    }

    /// Gives every item without a given ID one from the labels on its way, unique in the menu.
    /// Given IDs stay.
    pub fn assign_ids(&mut self) {
        fn given(items: &[Item], taken: &mut Vec<String>) {
            for item in items {
                if item.id_given {
                    taken.push(item.id.clone());
                }
                if let Some(children) = item.children() {
                    given(children, taken);
                }
            }
        }
        fn assign(items: &mut [Item], parent: &str, taken: &mut Vec<String>) {
            for item in items {
                if !item.id_given {
                    let slug = match slug(&item.label) {
                        slug if slug.is_empty() => slug_of_kind(item),
                        slug => slug,
                    };
                    let base = if parent.is_empty() {
                        slug
                    } else {
                        format!("{parent}/{slug}")
                    };
                    let mut id = base.clone();
                    let mut n = 2;
                    while taken.contains(&id) {
                        id = format!("{base}-{n}");
                        n += 1;
                    }
                    taken.push(id.clone());
                    item.id = id;
                }
                let id = item.id.clone();
                if let Some(children) = item.children_mut() {
                    assign(children, &id, taken);
                }
            }
        }
        let mut taken = Vec::new();
        given(&self.items, &mut taken);
        assign(&mut self.items, "", &mut taken);
    }

    /// The menu new users start with.
    pub fn starter() -> Self {
        let mut terminal = Item::command("Terminal", "exec \"${SHELL:-sh}\"");
        if let Kind::Command(command) = &mut terminal.kind {
            command.terminal = true;
            command.cwd = Some("~".into());
        }
        let mut space = Item::command("Free space", "df -h --output=avail / | tail -n 1");
        if let Kind::Command(command) = &mut space.kind {
            command.notify = Notify::Always;
        }
        let mut update = Item::command(
            "Update the system",
            "if command -v apt >/dev/null; then sudo apt update && sudo apt upgrade; \
             elif command -v dnf >/dev/null; then sudo dnf upgrade; \
             else echo 'Neither apt nor dnf is here.'; fi",
        );
        if let Kind::Command(command) = &mut update.kind {
            command.terminal = true;
            command.hold = true;
        }
        let mut lock = Item::command("Lock the screen", "loginctl lock-session");
        if let Kind::Command(command) = &mut lock.kind {
            command.confirm = true;
        }
        let mut menu = Self {
            items: vec![
                Item::open("Home folder", Open::Path("~".into())).with_icon("user-home-symbolic"),
                terminal.with_icon("utilities-terminal-symbolic"),
                Item::submenu(
                    "System",
                    vec![
                        space.with_icon("drive-harddisk-system-symbolic"),
                        update.with_icon("software-update-available-symbolic"),
                        Item::separator("Session"),
                        lock.with_icon("system-lock-screen-symbolic"),
                    ],
                )
                .with_icon("applications-system-symbolic"),
                Item::separator(""),
                Item::open(
                    "Project page",
                    Open::Url(
                        "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-command-applet"
                            .into(),
                    ),
                )
                .with_icon("help-about-symbolic"),
            ],
        };
        menu.assign_ids();
        menu
    }
}

fn slug_of_kind(item: &Item) -> String {
    slug(item.kind_name())
}

/// Lower-case letters and digits, with a dash between words.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_is_shown_as_asked() {
        assert!(ShowOutcome::Always.shows(true) && ShowOutcome::Always.shows(false));
        assert!(!ShowOutcome::Error.shows(true) && ShowOutcome::Error.shows(false));
        assert!(!ShowOutcome::Never.shows(true) && !ShowOutcome::Never.shows(false));
    }

    #[test]
    fn icons_are_files_or_names() {
        assert_eq!(
            Icon::parse("folder-symbolic"),
            Some(Icon::Name("folder-symbolic".into()))
        );
        assert_eq!(
            Icon::parse(" ~/icons/a.svg "),
            Some(Icon::File("~/icons/a.svg".into()))
        );
        assert_eq!(Icon::parse("/a.png").unwrap().as_str(), "/a.png");
        assert_eq!(Icon::parse("  "), None);
        assert!(Icon::Name("x".into()).path().is_none());
    }

    #[test]
    fn the_home_folder_is_expanded() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("~/a/b"), home.join("a/b"));
        assert_eq!(expand_home("~other/a"), PathBuf::from("~other/a"));
        assert_eq!(expand_home("/etc"), PathBuf::from("/etc"));
        assert_eq!(
            Icon::File("~/i.svg".into()).path().unwrap(),
            home.join("i.svg")
        );
    }

    #[test]
    fn slugs_keep_letters_and_digits() {
        assert_eq!(slug("Update the system!"), "update-the-system");
        assert_eq!(slug("  VPN  (work) "), "vpn-work");
        assert_eq!(slug("Größe 2"), "größe-2");
        assert_eq!(slug("--"), "");
    }

    #[test]
    fn ids_follow_the_labels_and_stay_unique() {
        let mut given = Item::command("Given", "true");
        given.id = "update".into();
        given.id_given = true;
        let mut menu = Menu {
            items: vec![
                Item::command("Update", "true"),
                given,
                Item::submenu(
                    "System",
                    vec![Item::command("Update", "true"), Item::separator("")],
                ),
                Item::separator(""),
                Item::separator(""),
            ],
        };
        menu.assign_ids();
        let ids: Vec<&str> = menu.walk().iter().map(|item| item.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "update-2",
                "update",
                "system",
                "system/update",
                "system/separator",
                "separator",
                "separator-2"
            ]
        );
        assert_eq!(menu.find("system/update").unwrap().label, "Update");
        assert!(menu.find("nothing").is_none());
    }

    #[test]
    fn the_starter_menu_has_unique_ids() {
        let menu = Menu::starter();
        let mut ids: Vec<&str> = menu.walk().iter().map(|item| item.id.as_str()).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
        assert!(menu.find("system/free-space").is_some());
    }

    #[test]
    fn kinds_have_names() {
        let items = [
            Item::command("a", "b"),
            Item::open("a", Open::Url("u".into())),
            Item::open("a", Open::Path("p".into())),
            Item::open("a", Open::App("x".into())),
            Item::open("a", Open::Copy("t".into())),
            Item::toggle(
                "a",
                Toggle {
                    on: "1".into(),
                    off: "0".into(),
                    state: ToggleState::Remember,
                },
            ),
            Item::submenu("a", Vec::new()),
            Item::separator(""),
        ];
        let mut names: Vec<&str> = items.iter().map(Item::kind_name).collect();
        names.dedup();
        assert_eq!(names.len(), 8);
        assert!(Item::separator("").is_separator());
        assert!(Item::separator("").children().is_none());
        assert_eq!(Tint::ALL.map(Tint::name)[1], "Green");
    }
}
