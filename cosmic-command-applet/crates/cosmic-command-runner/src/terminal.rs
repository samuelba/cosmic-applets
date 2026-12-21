//! A command run in a terminal, where the user sees it and can answer it.

use cosmic_applet_terminal::{Command, Programs};
use cosmic_command_core::menu::expand_home;

/// Runs the command given as `$1`, then tells how it ended and waits for Enter.
const HOLD: &str =
    "(eval \"$1\"); status=$?; printf '\\n[exit %s] Press Enter to close.' \"$status\"; read -r _";

/// The command that runs `run` with `shell` in the terminal the setting names, or the first one
/// found.
pub fn command(
    programs: &Programs,
    terminal: &str,
    shell: &[String],
    run: &str,
    hold: bool,
    cwd: Option<&str>,
    env: &[(String, String)],
) -> Result<Command, String> {
    let terminal = programs
        .terminal(terminal)
        .ok_or_else(|| "No terminal was found. Choose one in the settings.".to_owned())?;
    let mut argv = shell.to_vec();
    if hold {
        argv.extend([HOLD.to_owned(), "sh".to_owned(), run.to_owned()]);
    } else {
        argv.push(run.to_owned());
    }
    let mut command = cosmic_applet_terminal::in_terminal(&terminal, argv);
    command.env.extend(env.iter().cloned());
    if let Some(path) = programs.path() {
        command
            .env
            .push(("PATH".to_owned(), path.to_string_lossy().into_owned()));
    }
    if let Some(cwd) = cwd {
        let cwd = expand_home(cwd);
        if !cwd.is_dir() {
            return Err(format!("There is no folder {}.", cwd.display()));
        }
        command.cwd = Some(cwd);
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn sh() -> Vec<String> {
        vec!["/bin/sh".into(), "-c".into()]
    }

    #[test]
    fn the_command_goes_after_the_terminal_and_the_shell() {
        let programs = Programs::with_path(&OsString::from("/nonexistent"));
        let command = command(&programs, "kitty", &sh(), "htop", false, Some("/"), &[]).unwrap();
        assert_eq!(command.argv, ["kitty", "/bin/sh", "-c", "htop"]);
        assert_eq!(command.cwd.as_deref(), Some(std::path::Path::new("/")));
        assert!(command.env.iter().any(|(key, _)| key == "PATH"));
    }

    #[test]
    fn a_held_terminal_tells_how_it_ended() {
        let programs = Programs::with_path(&OsString::from("/nonexistent"));
        let env = [("A".to_owned(), "1".to_owned())];
        let command = command(&programs, "foot", &sh(), "make", true, None, &env).unwrap();
        assert_eq!(command.argv[..3], ["foot", "/bin/sh", "-c"]);
        assert_eq!(command.argv[3], HOLD);
        assert_eq!(command.argv[4..], ["sh", "make"]);
        assert!(command.env.contains(&("A".into(), "1".into())));
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", HOLD, "sh", "echo hi; exit 3"])
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "hi\n\n[exit 3] Press Enter to close."
        );
    }

    #[test]
    fn without_a_terminal_or_folder_it_says_so() {
        let programs = Programs::with_path(&OsString::from("/nonexistent"));
        assert!(command(&programs, "", &sh(), "x", false, None, &[]).is_err());
        let error = command(
            &programs,
            "kitty",
            &sh(),
            "x",
            false,
            Some("/nonexistent/x"),
            &[],
        );
        assert_eq!(error.unwrap_err(), "There is no folder /nonexistent/x.");
    }
}
