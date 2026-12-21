//! What the applets need to start programs: where programs are, which terminal to open, and a
//! command that starts without holding up the applet. Each command is a list of arguments, run
//! without a shell unless it asks for one.

use std::ffi::OsString;
use std::path::PathBuf;

/// The terminals tried, in order, when the user named none: how each runs a command.
pub const TERMINALS: [&[&str]; 8] = [
    &["xdg-terminal-exec"],
    &["cosmic-term", "-e"],
    &["ptyxis", "--"],
    &["gnome-terminal", "--"],
    &["konsole", "-e"],
    &["kitty"],
    &["alacritty", "-e"],
    &["foot"],
];

/// A program to start, with its arguments and what it needs in its environment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Command {
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
    /// The folder to start in, else the applet's.
    pub cwd: Option<PathBuf>,
}

impl Command {
    pub fn new(argv: Vec<String>) -> Self {
        Self {
            argv,
            ..Self::default()
        }
    }

    /// Starts the program detached from the applet's input and output, and reaps it once it
    /// ends.
    pub fn spawn(&self) -> Result<(), String> {
        let (program, args) = self
            .argv
            .split_first()
            .ok_or_else(|| "There is nothing to run.".to_owned())?;
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        command
            .spawn()
            .map(|mut child| {
                std::thread::spawn(move || child.wait());
            })
            .map_err(|error| format!("{program} does not start: {error}"))
    }
}

/// Where programs are looked for: `PATH`, the usual places, and `~/.local/bin`, where tools
/// install themselves for one user but which the panel's `PATH` may lack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    dirs: Vec<PathBuf>,
}

impl Programs {
    pub fn current() -> Self {
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        dirs.extend(["/usr/bin".into(), "/usr/local/bin".into()]);
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/bin"));
        }
        Self { dirs }
    }

    pub fn with_path(path: &OsString) -> Self {
        Self {
            dirs: std::env::split_paths(path).collect(),
        }
    }

    /// The folders, joined as `PATH` would hold them, for the commands started.
    pub fn path(&self) -> Option<OsString> {
        let mut dirs: Vec<&PathBuf> = Vec::new();
        for dir in &self.dirs {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        std::env::join_paths(dirs).ok()
    }

    pub fn find(&self, name: &str) -> Option<String> {
        self.dirs
            .iter()
            .map(|dir| dir.join(name))
            .find(|file| file.is_file())
            .map(|file| file.to_string_lossy().into_owned())
    }

    /// The terminals this computer has, as the setting names them.
    pub fn terminals(&self) -> Vec<String> {
        TERMINALS
            .iter()
            .filter(|terminal| self.find(terminal[0]).is_some())
            .map(|terminal| terminal.join(" "))
            .collect()
    }

    /// The terminal the user named, else the first one this computer has.
    pub fn terminal(&self, chosen: &str) -> Option<Vec<String>> {
        let chosen: Vec<String> = chosen.split_whitespace().map(str::to_owned).collect();
        if !chosen.is_empty() {
            return Some(chosen);
        }
        TERMINALS.iter().find_map(|terminal| {
            let program = self.find(terminal[0])?;
            let mut argv = vec![program];
            argv.extend(terminal[1..].iter().map(|arg| (*arg).to_owned()));
            Some(argv)
        })
    }
}

/// `command` in `terminal`.
pub fn in_terminal(terminal: &[String], command: Vec<String>) -> Command {
    let mut argv = terminal.to_vec();
    argv.extend(command);
    Command::new(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs(names: &[&str]) -> (tempfile::TempDir, Programs) {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let programs = Programs::with_path(&dir.path().as_os_str().to_owned());
        (dir, programs)
    }

    #[test]
    fn the_chosen_terminal_comes_first() {
        let (dir, programs) = programs(&["ptyxis", "kitty"]);
        assert_eq!(
            programs.terminal(" wezterm  start -- ").unwrap(),
            ["wezterm", "start", "--"]
        );
        let found = programs.terminal("").unwrap();
        assert_eq!(found[0], dir.path().join("ptyxis").to_string_lossy());
        assert_eq!(found[1], "--");
        assert_eq!(programs.terminals(), ["ptyxis --", "kitty"]);
        let command = in_terminal(&found, vec!["x".into()]);
        assert_eq!(command.argv.last().unwrap(), "x");
    }

    #[test]
    fn without_a_terminal_there_is_none() {
        let (_dir, programs) = programs(&[]);
        assert!(programs.terminal("").is_none());
        assert!(programs.terminals().is_empty());
        assert!(programs.find("kitty").is_none());
    }

    #[test]
    fn the_path_lists_each_folder_once() {
        let programs = Programs::with_path(&OsString::from("/a:/b:/a"));
        assert_eq!(programs.path().unwrap(), "/a:/b");
        let current = Programs::current();
        assert!(current.dirs.contains(&PathBuf::from("/usr/bin")));
    }

    #[test]
    fn an_empty_command_does_not_start() {
        assert!(Command::default().spawn().is_err());
    }

    #[test]
    fn a_command_starts_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let command = Command {
            argv: vec!["/bin/sh".into(), "-c".into(), "touch here".into()],
            env: Vec::new(),
            cwd: Some(dir.path().to_owned()),
        };
        command.spawn().unwrap();
        let file = dir.path().join("here");
        for _ in 0..100 {
            if file.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the command did not run in its folder");
    }

    #[test]
    fn a_missing_program_is_told() {
        let command = Command::new(vec!["/nonexistent/program".into()]);
        let error = command.spawn().unwrap_err();
        assert!(error.starts_with("/nonexistent/program does not start"));
    }
}
