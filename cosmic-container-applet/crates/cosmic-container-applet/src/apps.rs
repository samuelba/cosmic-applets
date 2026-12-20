//! The apps that `distrobox-export` put in this user's application menu, by the box they run in.
//!
//! Such an entry runs `distrobox-enter -n <box> -- <app>`. The launchers distrobox makes for
//! entering a box run `distrobox enter <box>` and are no app.

use std::path::{Path, PathBuf};

/// One exported app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// The box it runs in.
    pub container: String,
    /// What its entry runs, without the field codes for files.
    pub argv: Vec<String>,
}

/// This user's applications folder.
pub fn folder() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    Some(data.join("applications"))
}

/// The exported apps in `folder`, by name.
pub fn exported(folder: &Path) -> Vec<App> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut apps: Vec<App> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "desktop"))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .filter_map(|text| parse(&text))
        .collect();
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

/// The app a desktop entry exports, if it is one.
pub fn parse(text: &str) -> Option<App> {
    let mut in_entry = false;
    let (mut name, mut exec, mut hidden) = (None, None, false);
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        match line.split_once('=') {
            Some(("Name", value)) => name = Some(value.trim().to_owned()),
            Some(("Exec", value)) => exec = Some(value.trim().to_owned()),
            Some(("NoDisplay" | "Hidden", value)) => hidden |= value.trim() == "true",
            _ => {}
        }
    }
    if hidden {
        return None;
    }
    let argv = split(&exec?);
    let program = Path::new(argv.first()?).file_name()?;
    if program != "distrobox-enter" {
        return None;
    }
    let end = argv.iter().position(|arg| arg == "--")?;
    let container = argv[1..end]
        .windows(2)
        .find(|pair| pair[0] == "-n" || pair[0] == "--name")
        .map(|pair| pair[1].clone())?;
    Some(App {
        name: name.filter(|name| !name.is_empty())?,
        container,
        argv,
    })
}

/// An `Exec` value as arguments: quotes as the desktop entry spec has them, and without the
/// field codes such as `%F`, as no file is passed.
pub fn split(exec: &str) -> Vec<String> {
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    argv.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        argv.push(current);
    }
    argv.retain(|arg| !(arg.len() == 2 && arg.starts_with('%')));
    argv
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORTED: &str = r#"[Desktop Entry]
Name=Rqt Multiplot  (on dev)
Exec=/home/u/.local/bin/distrobox-enter  -n dev  --   "/usr/bin/rqt multiplot"  %F
Icon=/home/u/.local/share/icons/rqt.png
Type=Application

[Desktop Action Remove]
Name=Remove
Exec=/home/u/.local/bin/distrobox rm dev
"#;

    const LAUNCHER: &str =
        "[Desktop Entry]\nName=Dev\nExec=/home/u/.local/bin/distrobox enter  dev\n";

    #[test]
    fn exported_apps_name_their_box() {
        let app = parse(EXPORTED).unwrap();
        assert_eq!(app.name, "Rqt Multiplot  (on dev)");
        assert_eq!(app.container, "dev");
        assert_eq!(
            app.argv,
            [
                "/home/u/.local/bin/distrobox-enter",
                "-n",
                "dev",
                "--",
                "/usr/bin/rqt multiplot"
            ]
        );
    }

    #[test]
    fn launchers_and_hidden_entries_are_no_apps() {
        assert_eq!(parse(LAUNCHER), None);
        assert_eq!(
            parse(&format!("{EXPORTED}\n[Desktop Entry]\nNoDisplay=true")),
            None
        );
        assert_eq!(
            parse("[Desktop Entry]\nName=X\nExec=distrobox-enter -n dev app\n"),
            None
        );
        assert_eq!(
            parse("[Desktop Entry]\nExec=distrobox-enter -n dev -- app\n"),
            None
        );
        assert_eq!(
            parse("[Desktop Entry]\nName=X\nExec=sh -c x distrobox-enter -n dev -- app\n"),
            None
        );
        assert_eq!(
            parse("[Desktop Entry]\nName=X\nExec=distrobox-enter -- app -n dev\n"),
            None
        );
    }

    #[test]
    fn quotes_hold_spaces_and_escapes() {
        assert_eq!(split(r#"a "b c" "d\"e" """#), ["a", "b c", "d\"e", ""]);
        assert_eq!(split("  "), Vec::<String>::new());
    }

    #[test]
    fn a_folder_is_read_by_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.desktop"), EXPORTED).unwrap();
        std::fs::write(
            dir.path().join("a.desktop"),
            EXPORTED.replace("Rqt Multiplot", "Atom"),
        )
        .unwrap();
        std::fs::write(dir.path().join("dev.desktop"), LAUNCHER).unwrap();
        std::fs::write(dir.path().join("notes.txt"), EXPORTED).unwrap();
        let names: Vec<_> = exported(dir.path()).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Atom  (on dev)", "Rqt Multiplot  (on dev)"]);
        assert!(exported(&dir.path().join("missing")).is_empty());
    }
}
