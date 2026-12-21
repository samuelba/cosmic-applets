//! The applications this computer has, by their desktop files.

use std::path::PathBuf;

use freedesktop_desktop_entry::{DesktopEntry, Iter, default_paths};

/// An application to choose in the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The name of its desktop file without `.desktop`.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

fn entries() -> impl Iterator<Item = DesktopEntry> {
    Iter::new(default_paths())
        .filter_map(|path| DesktopEntry::from_path(path, None::<&[&str]>).ok())
}

/// The applications that show in the launcher, by name.
pub fn all() -> Vec<App> {
    let mut apps: Vec<App> = entries()
        .filter(|entry| !entry.no_display() && entry.exec().is_some())
        .map(|entry| App {
            id: entry.appid.clone(),
            name: entry
                .name(&[] as &[&str])
                .map_or_else(|| entry.appid.clone(), std::borrow::Cow::into_owned),
            icon: entry.icon().map(str::to_owned),
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// The desktop file of the application `id`, as in `org.gnome.Nautilus`.
fn find(id: &str) -> Option<DesktopEntry> {
    let id = id.trim().trim_end_matches(".desktop");
    entries().find(|entry| entry.appid.eq_ignore_ascii_case(id))
}

/// The command that starts the application `id`, and where its desktop file is.
pub fn command(id: &str) -> Result<(Vec<String>, PathBuf), String> {
    command_with(id, &[])
}

/// The command that starts the application `id` with `files`, and where its desktop file is.
/// The files go where its desktop file says (`%f`, `%U` and the like), else at the end.
pub fn command_with(id: &str, files: &[&str]) -> Result<(Vec<String>, PathBuf), String> {
    let entry = find(id).ok_or_else(|| format!("There is no application {id}."))?;
    let argv =
        argv_with(&entry, files).map_err(|error| format!("{id} cannot be started: {error}"))?;
    Ok((argv, entry.path))
}

fn argv_with(
    entry: &DesktopEntry,
    files: &[&str],
) -> Result<Vec<String>, freedesktop_desktop_entry::ExecError> {
    let mut argv = entry.parse_exec_with_uris(files, &[] as &[&str])?;
    for file in files {
        if !argv.iter().any(|arg| arg == file) {
            argv.push((*file).to_owned());
        }
    }
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_where_the_desktop_file_says() {
        let dir = tempfile::tempdir().unwrap();
        let argv = |exec: &str| {
            let path = dir.path().join("t.desktop");
            std::fs::write(
                &path,
                format!("[Desktop Entry]\nType=Application\nName=T\nExec={exec}\n"),
            )
            .unwrap();
            let entry = DesktopEntry::from_path(&path, None::<&[&str]>).unwrap();
            argv_with(&entry, &["/c/menu.toml"]).unwrap()
        };
        assert_eq!(
            argv("code --new-window %F"),
            ["code", "--new-window", "/c/menu.toml"]
        );
        assert_eq!(argv("gedit"), ["gedit", "/c/menu.toml"]);
    }

    #[test]
    fn a_missing_application_is_told() {
        assert_eq!(
            command("no.such.App").unwrap_err(),
            "There is no application no.such.App."
        );
        // Whatever this computer has, each has an ID and a name.
        for app in all() {
            assert!(!app.id.is_empty() && !app.name.is_empty());
        }
    }
}
