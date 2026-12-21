//! Pages, files, folders and applications, handed to the desktop.

use std::path::Path;

use cosmic_applet_terminal::Command;
use cosmic_command_core::Open;
use cosmic_command_core::file::is_url;
use cosmic_command_core::menu::expand_home;

/// Opens `target` in the program the desktop picks for it. Copying is the applet's to do, as
/// the clipboard belongs to its window.
pub fn open(target: &Open) -> Result<(), String> {
    match target {
        Open::Url(url) => {
            if !is_url(url) {
                return Err(format!("“{url}” is no address."));
            }
            open::that_detached(url).map_err(|error| format!("Cannot open {url}: {error}"))
        }
        Open::Path(path) => {
            let full = expand_home(path);
            if !full.exists() {
                return Err(format!("There is no {}.", full.display()));
            }
            open::that_detached(&full)
                .map_err(|error| format!("Cannot open {}: {error}", full.display()))
        }
        Open::App(id) => {
            let (argv, _) = crate::apps::command(id)?;
            Command::new(argv).spawn()
        }
        Open::Copy(_) => Ok(()),
    }
}

/// Opens the text file `path` in the application chosen for its type `mime`, else in the one
/// chosen for plain text, the text editor. A type without an application of its own (TOML,
/// often) would else go to whatever claims it, such as a web browser that downloads it.
pub fn open_text(path: &Path, mime: &str) -> Result<(), String> {
    let file = path.to_string_lossy();
    for mime in [mime, "text/plain"] {
        let Some(id) = default_app(mime) else {
            continue;
        };
        match crate::apps::command_with(&id, &[&file]) {
            Ok((argv, _)) => return Command::new(argv).spawn(),
            Err(error) => tracing::debug!(%error, mime, "the application for it does not start"),
        }
    }
    open::that_detached(path).map_err(|error| format!("Cannot open {}: {error}", path.display()))
}

/// The desktop file of the application chosen for `mime`, as xdg-mime tells it.
fn default_app(mime: &str) -> Option<String> {
    let output = std::process::Command::new("xdg-mime")
        .args(["query", "default", mime])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8(output.stdout).ok()?;
    let id = id.lines().next()?.trim();
    (output.status.success() && !id.is_empty()).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_there_is_not_opened() {
        assert_eq!(
            open(&Open::Path("/nonexistent/file".into())).unwrap_err(),
            "There is no /nonexistent/file."
        );
        assert_eq!(
            open(&Open::Url("example.org".into())).unwrap_err(),
            "“example.org” is no address."
        );
        assert!(open(&Open::App("no.such.App".into())).is_err());
        assert!(open(&Open::Copy("text".into())).is_ok());
    }
}
