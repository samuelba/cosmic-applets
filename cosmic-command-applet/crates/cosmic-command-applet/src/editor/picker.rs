//! What the editor offers to choose from: the icons of the installed themes, and the
//! applications.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cosmic_command_core::filter;
use cosmic_command_core::menu::expand_home;
use cosmic_command_runner::apps::App;

/// How many icons the picker shows at once.
pub const SHOWN: usize = 120;
/// How big the picker shows an icon.
pub const PREVIEW: u16 = 32;
/// The themes every lookup ends in, after the theme's own parents.
const FALLBACK_THEMES: [&str; 4] = ["Cosmic", "hicolor", "gnome", "Yaru"];

/// An icon the picker offers: its name, and the file the theme shows for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconFile {
    pub name: String,
    pub path: PathBuf,
}

/// What the picker is choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picking {
    Icon,
    App,
}

/// The folders icons are in: the `icons` folders of the data folders, and `~/.icons`.
pub fn icon_folders() -> Vec<PathBuf> {
    let home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| expand_home("~/.local/share"), PathBuf::from);
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let mut folders = vec![expand_home("~/.icons"), home.join("icons")];
    folders.extend(
        system
            .split(':')
            .filter(|dir| !dir.is_empty())
            .map(|dir| Path::new(dir).join("icons")),
    );
    folders.dedup();
    folders
}

/// The themes a named icon is looked for in, in the order libcosmic tries them: the icon theme,
/// then COSMIC's, each with its own parents and the fallback themes.
pub fn theme_chain(folders: &[PathBuf], theme: &str) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    for first in [theme, cosmic::icon_theme::COSMIC] {
        let parents = read_index(folders, first).map(|index| index.inherits);
        let themes = std::iter::once(first.to_owned())
            .chain(parents.into_iter().flatten())
            .chain(FALLBACK_THEMES.map(str::to_owned));
        for theme in themes {
            if !chain.contains(&theme) && index_file(folders, &theme).is_some() {
                chain.push(theme);
            }
        }
    }
    chain
}

/// The icons the configured theme shows, as [`icons`] finds them.
pub fn theme_icons() -> Vec<IconFile> {
    let folders = icon_folders();
    let chain = theme_chain(&folders, &cosmic::icon_theme::default());
    icons(&folders, &chain)
}

/// The icons the themes of `chain` show, sorted by name: each once, with the file of the first
/// theme that has it.
pub fn icons(folders: &[PathBuf], chain: &[String]) -> Vec<IconFile> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for theme in chain {
        let Some(shared) = read_index(folders, theme) else {
            continue;
        };
        let mut best = BTreeMap::new();
        for folder in folders {
            let root = folder.join(theme);
            let own = std::fs::read_to_string(root.join("index.theme"))
                .ok()
                .map(|index| ThemeIndex::parse(&index));
            for (dir, size) in &own.as_ref().unwrap_or(&shared).dirs {
                collect(&root.join(dir), *size, &mut best);
            }
        }
        for (name, (_, path)) in best {
            found.entry(name).or_insert(path);
        }
    }
    found
        .into_iter()
        .map(|(name, path)| IconFile { name, path })
        .collect()
}

/// What a theme's `index.theme` says: its parents, and its folders with their icons' size.
#[derive(Debug, Default, PartialEq, Eq)]
struct ThemeIndex {
    inherits: Vec<String>,
    dirs: Vec<(String, u32)>,
}

impl ThemeIndex {
    fn parse(index: &str) -> Self {
        let mut parsed = Self::default();
        let mut section = "";
        for line in index.lines().map(str::trim) {
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                section = name;
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (section, key.trim()) {
                ("Icon Theme", "Inherits") => {
                    parsed.inherits = value
                        .split(',')
                        .map(str::trim)
                        .filter(|parent| !parent.is_empty() && *parent != "hicolor")
                        .map(str::to_owned)
                        .collect();
                }
                ("Icon Theme", _) => {}
                (dir, "Size") => {
                    if let Ok(size) = value.trim().parse() {
                        parsed.dirs.push((dir.to_owned(), size));
                    }
                }
                _ => {}
            }
        }
        parsed
    }
}

fn index_file(folders: &[PathBuf], theme: &str) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join(theme).join("index.theme"))
        .find(|index| index.is_file())
}

fn read_index(folders: &[PathBuf], theme: &str) -> Option<ThemeIndex> {
    let index = std::fs::read_to_string(index_file(folders, theme)?).ok()?;
    Some(ThemeIndex::parse(&index))
}

fn collect(dir: &Path, size: u32, best: &mut BTreeMap<String, (u32, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        let (Some(rank), Some(stem)) = (
            rank(&path, size),
            path.file_stem().and_then(|stem| stem.to_str()),
        ) else {
            continue;
        };
        // Some themes name a symbolic png `name-symbolic.symbolic.png`.
        let name = stem.trim_end_matches(".symbolic");
        if best.get(name).is_none_or(|(kept, _)| rank < *kept) {
            best.insert(name.to_owned(), (rank, path));
        }
    }
}

/// How well a file shows in the picker, lower is better: an svg, then the png nearest its size.
fn rank(path: &Path, size: u32) -> Option<u32> {
    match path.extension()?.to_str()? {
        "svg" => Some(0),
        "png" => Some(1 + size.abs_diff(u32::from(PREVIEW))),
        _ => None,
    }
}

/// The icons whose names hold `query`: whole matches, then those that start with it, then the
/// rest; symbolic ones first in each, as the menu shows those best.
pub fn find_icons<'a>(icons: &'a [IconFile], query: &str) -> Vec<&'a IconFile> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(u8, bool, &IconFile)> = icons
        .iter()
        .filter_map(|icon| {
            let lower = icon.name.to_lowercase();
            let plain = lower.trim_end_matches("-symbolic");
            let rank = if query.is_empty() {
                2
            } else if plain == query || lower == query {
                0
            } else if lower.starts_with(&query) {
                1
            } else if lower.contains(&query) {
                2
            } else {
                return None;
            };
            Some((rank, !lower.ends_with("-symbolic"), icon))
        })
        .collect();
    found.sort_unstable_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
    found
        .into_iter()
        .take(SHOWN)
        .map(|(_, _, icon)| icon)
        .collect()
}

/// The applications whose name or ID matches `query`, best first.
pub fn find_apps<'a>(apps: &'a [App], query: &str) -> Vec<&'a App> {
    let mut found: Vec<(u32, &App)> = apps
        .iter()
        .filter_map(|app| {
            let score = filter::score(query, &app.name).max(filter::score(query, &app.id))?;
            Some((score, app))
        })
        .collect();
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    found.into_iter().map(|(_, app)| app).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn theme(icons: &Path, name: &str, index: &str) {
        std::fs::create_dir_all(icons.join(name)).unwrap();
        std::fs::write(icons.join(name).join("index.theme"), index).unwrap();
    }

    #[test]
    fn the_chain_follows_the_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let icons = dir.path().join("icons");
        theme(
            &icons,
            "Mine",
            "[Icon Theme]\nName=Mine\nInherits=Parent, hicolor\n",
        );
        theme(&icons, "Parent", "[Icon Theme]\nInherits=Grandparent\n");
        theme(&icons, "Grandparent", "[Icon Theme]\n");
        theme(&icons, "Cosmic", "[Icon Theme]\nInherits=Pop,hicolor\n");
        theme(&icons, "Pop", "[Icon Theme]\n");
        theme(&icons, "hicolor", "[Icon Theme]\n");
        let folders = [dir.path().join("missing"), icons];
        assert_eq!(
            theme_chain(&folders, "Mine"),
            ["Mine", "Parent", "Cosmic", "hicolor", "Pop"]
        );
        assert_eq!(
            theme_chain(&folders, "Cosmic"),
            ["Cosmic", "Pop", "hicolor"]
        );
        assert_eq!(theme_chain(&folders, "Gone"), ["Cosmic", "hicolor", "Pop"]);
    }

    #[test]
    fn an_index_names_parents_and_sized_folders() {
        let index = "[Icon Theme]\nInherits = B , hicolor,C,\nDirectories=16x16/apps\n\n\
                     [16x16/apps]\nSize=16\nInherits=Nope\n\n[scalable/apps]\nSize = 64\n\
                     Type=Scalable\n\n[broken]\nType=Fixed\n";
        assert_eq!(
            ThemeIndex::parse(index),
            ThemeIndex {
                inherits: vec!["B".into(), "C".into()],
                dirs: vec![("16x16/apps".into(), 16), ("scalable/apps".into(), 64)],
            }
        );
    }

    #[test]
    fn icons_come_from_the_first_theme_of_the_chain() {
        let dir = tempfile::tempdir().unwrap();
        let icons = dir.path().join("icons");
        let local = dir.path().join("local");
        theme(&icons, "Cosmic", "[scalable/places]\nSize=16\n");
        theme(
            &icons,
            "hicolor",
            "[16x16/apps]\nSize=16\n[16x16/places]\nSize=16\n[32x32/apps]\nSize=32\n\
             [256x256/apps]\nSize=256\n",
        );
        touch(&icons.join("Cosmic/scalable/places/folder-symbolic.svg"));
        touch(&icons.join("hicolor/16x16/places/folder-symbolic.symbolic.png"));
        touch(&icons.join("hicolor/16x16/apps/firefox.png"));
        touch(&icons.join("hicolor/256x256/apps/firefox.png"));
        touch(&icons.join("hicolor/16x16/apps/readme.txt"));
        touch(&icons.join("hicolor/apps/undeclared.svg"));
        touch(&icons.join("breeze/actions/22/edit-cut.svg"));
        touch(&local.join("hicolor/32x32/apps/firefox.png"));
        touch(&local.join("hicolor/32x32/apps/mine.svg"));
        let chain = ["Cosmic".to_owned(), "hicolor".to_owned()];
        let found = super::icons(&[local.clone(), icons.clone()], &chain);
        let found: Vec<(&str, PathBuf)> = found
            .iter()
            .map(|icon| {
                (
                    icon.name.as_str(),
                    icon.path.strip_prefix(dir.path()).unwrap().into(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("firefox", "local/hicolor/32x32/apps/firefox.png".into()),
                (
                    "folder-symbolic",
                    "icons/Cosmic/scalable/places/folder-symbolic.svg".into()
                ),
                ("mine", "local/hicolor/32x32/apps/mine.svg".into()),
            ]
        );
    }

    #[test]
    fn folders_follow_the_data_folders() {
        let folders = icon_folders();
        assert!(
            folders
                .iter()
                .all(|folder| folder.ends_with("icons") || folder.ends_with(".icons"))
        );
        assert!(!folders.is_empty());
    }

    #[test]
    fn icons_are_found_best_first() {
        let icons: Vec<IconFile> = [
            "folder",
            "folder-symbolic",
            "folder-open-symbolic",
            "user-home-folder",
            "network",
        ]
        .map(|name| IconFile {
            name: name.to_owned(),
            path: PathBuf::from(format!("{name}.svg")),
        })
        .into();
        let names = |query| {
            find_icons(&icons, query)
                .into_iter()
                .map(|icon| icon.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("Folder"),
            [
                "folder-symbolic",
                "folder",
                "folder-open-symbolic",
                "user-home-folder"
            ]
        );
        assert_eq!(names("").len(), 5);
        assert_eq!(names("").first(), Some(&"folder-open-symbolic"));
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn apps_are_found_by_name_or_id() {
        let app = |id: &str, name: &str| App {
            id: id.into(),
            name: name.into(),
            icon: None,
        };
        let apps = [
            app("org.gnome.Nautilus", "Files"),
            app("firefox", "Firefox Web Browser"),
            app("com.system76.CosmicFiles", "COSMIC Files"),
        ];
        let names = |query| {
            find_apps(&apps, query)
                .into_iter()
                .map(|app| app.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("files"), ["Files", "COSMIC Files"]);
        assert_eq!(names("nautilus"), ["Files"]);
        assert_eq!(names("").len(), 3);
    }
}
