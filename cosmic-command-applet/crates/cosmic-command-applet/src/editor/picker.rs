//! What the editor offers to choose from: the icons of the installed themes, and the
//! applications.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use cosmic_command_core::filter;
use cosmic_command_core::menu::expand_home;
use cosmic_command_runner::apps::App;

/// How many icons the picker shows at once.
pub const SHOWN: usize = 120;
/// How deep a theme's folders go: size, then context, then the files, or the other way round.
const DEPTH: usize = 4;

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

/// The names of every icon in `folders`' themes, sorted, each once.
pub fn icon_names(folders: &[PathBuf]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for folder in folders {
        let Ok(themes) = std::fs::read_dir(folder) else {
            continue;
        };
        for theme in themes.flatten() {
            collect(&theme.path(), DEPTH, &mut names);
        }
    }
    names.into_iter().collect()
}

fn collect(dir: &Path, depth: usize, names: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect(&path, depth - 1, names);
            }
            continue;
        }
        let is_image = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext == "svg" || ext == "png");
        if let (true, Some(stem)) = (is_image, path.file_stem().and_then(|stem| stem.to_str())) {
            // Some themes name a symbolic png `name-symbolic.symbolic.png`.
            names.insert(stem.trim_end_matches(".symbolic").to_owned());
        }
    }
}

/// The icons whose names hold `query`: whole matches, then those that start with it, then the
/// rest; symbolic ones first in each, as the menu shows those best.
pub fn find_icons<'a>(names: &'a [String], query: &str) -> Vec<&'a str> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(u8, bool, &str)> = names
        .iter()
        .filter_map(|name| {
            let lower = name.to_lowercase();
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
            Some((rank, !lower.ends_with("-symbolic"), name.as_str()))
        })
        .collect();
    found.sort_unstable();
    found
        .into_iter()
        .take(SHOWN)
        .map(|(_, _, name)| name)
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

    #[test]
    fn names_come_from_every_theme_once() {
        let dir = tempfile::tempdir().unwrap();
        let icons = dir.path().join("icons");
        touch(&icons.join("Cosmic/scalable/places/folder-symbolic.svg"));
        touch(&icons.join("Adwaita/16x16/places/folder-symbolic.symbolic.png"));
        touch(&icons.join("hicolor/48x48/apps/firefox.png"));
        touch(&icons.join("hicolor/48x48/apps/readme.txt"));
        touch(&icons.join("hicolor/index.theme"));
        let names = icon_names(&[icons, dir.path().join("missing")]);
        assert_eq!(names, ["firefox", "folder-symbolic"]);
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
        let names: Vec<String> = [
            "folder",
            "folder-symbolic",
            "folder-open-symbolic",
            "user-home-folder",
            "network",
        ]
        .map(str::to_owned)
        .into();
        assert_eq!(
            find_icons(&names, "Folder"),
            [
                "folder-symbolic",
                "folder",
                "folder-open-symbolic",
                "user-home-folder"
            ]
        );
        assert_eq!(find_icons(&names, "").len(), 5);
        assert_eq!(
            find_icons(&names, "").first(),
            Some(&"folder-open-symbolic")
        );
        assert!(find_icons(&names, "zzz").is_empty());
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
