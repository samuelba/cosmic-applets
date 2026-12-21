//! The commands that open a shell or the logs of a container in a terminal. Each is a list of
//! arguments, run without a shell, so that no name can smuggle in a command.

pub use cosmic_applet_terminal::{Command, Programs};
use cosmic_container_core::{Container, Engine, Kind};

/// Opens bash where there is one, else sh.
const SHELL: &str = "command -v bash >/dev/null 2>&1 && exec bash || exec sh";
const LOG_LINES: &str = "200";
/// Runs its arguments, then waits for Enter, so the terminal stays open once the logs of a
/// stopped container end.
const HOLD: &str = "\"$@\"; printf '\\nPress Enter to close.'; read -r _";

/// Whether `name` is one Docker and Podman accept, so it is safe as an argument.
pub fn is_container_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// The command that opens a shell in the container: its own tool for a distrobox or a toolbox,
/// `exec` for the rest.
pub fn shell(programs: &Programs, container: &Container) -> Result<Vec<String>, String> {
    if !is_container_name(&container.name) {
        return Err(format!("“{}” is no container name.", container.name));
    }
    let name = container.name.clone();
    let tool = |tool: &str| {
        programs
            .find(tool)
            .ok_or_else(|| format!("{tool} is not installed."))
    };
    Ok(match container.kind {
        Kind::Distrobox => vec![tool("distrobox")?, "enter".into(), name],
        Kind::Toolbox => vec![tool("toolbox")?, "enter".into(), name],
        _ => vec![
            tool(container.engine.program())?,
            "exec".into(),
            "-it".into(),
            name,
            "sh".into(),
            "-c".into(),
            SHELL.into(),
        ],
    })
}

/// The command that follows the container's logs.
pub fn logs(programs: &Programs, container: &Container) -> Result<Vec<String>, String> {
    if !is_container_name(&container.name) {
        return Err(format!("“{}” is no container name.", container.name));
    }
    let program = container.engine.program();
    let program = programs
        .find(program)
        .ok_or_else(|| format!("{program} is not installed."))?;
    Ok(vec![
        "/bin/sh".into(),
        "-c".into(),
        HOLD.into(),
        "sh".into(),
        program,
        "logs".into(),
        "--follow".into(),
        "--tail".into(),
        LOG_LINES.into(),
        container.name.clone(),
    ])
}

/// `command` in `terminal`. A distrobox is told which engine holds it, as distrobox otherwise
/// asks the one its own config names.
pub fn in_terminal(terminal: &[String], command: Vec<String>, engine: Engine) -> Command {
    let mut command = cosmic_applet_terminal::in_terminal(terminal, command);
    command.env.push((
        "DBX_CONTAINER_MANAGER".to_owned(),
        engine.program().to_owned(),
    ));
    command
}

#[cfg(test)]
mod tests {
    use cosmic_container_core::{Exit, Health, State};

    use super::*;

    fn container(name: &str, kind: Kind, engine: Engine) -> Container {
        Container {
            engine,
            id: "id".into(),
            name: name.into(),
            image: "img".into(),
            kind,
            state: State::Running,
            health: Health::None,
            exit: Exit::default(),
            ports: Vec::new(),
            addresses: Vec::new(),
            created: None,
            started: None,
            finished: None,
        }
    }

    fn programs(names: &[&str]) -> (tempfile::TempDir, Programs) {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let programs = Programs::with_path(&dir.path().as_os_str().to_owned());
        (dir, programs)
    }

    #[test]
    fn names_are_checked_before_they_are_passed_on() {
        assert!(is_container_name("rqt-multiplot_el9.jazzy"));
        assert!(!is_container_name(""));
        assert!(!is_container_name("-rm"));
        assert!(!is_container_name("a b"));
        assert!(!is_container_name("a;rm"));
        let (_dir, programs) = programs(&["docker"]);
        let bad = container("-x", Kind::Plain, Engine::Docker);
        assert!(shell(&programs, &bad).is_err());
        assert!(logs(&programs, &bad).is_err());
    }

    #[test]
    fn boxes_are_entered_with_their_own_tool() {
        let (dir, programs) = programs(&["distrobox", "toolbox", "podman"]);
        let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        let dev = container("dev", Kind::Distrobox, Engine::Docker);
        assert_eq!(
            shell(&programs, &dev).unwrap(),
            [path("distrobox"), "enter".into(), "dev".into()]
        );
        let tb = container("fedora", Kind::Toolbox, Engine::Podman);
        assert_eq!(shell(&programs, &tb).unwrap()[1], "enter");
        let web = container("web", Kind::Plain, Engine::Podman);
        let argv = shell(&programs, &web).unwrap();
        assert_eq!(
            argv[..4],
            [path("podman"), "exec".into(), "-it".into(), "web".into()]
        );
        assert_eq!(argv.last().unwrap(), SHELL);
    }

    #[test]
    fn a_missing_tool_is_told() {
        let (_dir, programs) = programs(&[]);
        let dev = container("dev", Kind::Distrobox, Engine::Docker);
        assert_eq!(
            shell(&programs, &dev),
            Err("distrobox is not installed.".into())
        );
        let web = container("web", Kind::Plain, Engine::Docker);
        assert_eq!(
            logs(&programs, &web),
            Err("docker is not installed.".into())
        );
    }

    #[test]
    fn logs_follow_the_last_lines() {
        let (_dir, programs) = programs(&["docker"]);
        let web = container("web", Kind::Plain, Engine::Docker);
        let argv = logs(&programs, &web).unwrap();
        assert_eq!(argv[..4], ["/bin/sh", "-c", HOLD, "sh"]);
        assert_eq!(argv[5..], ["logs", "--follow", "--tail", "200", "web"]);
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
        let command = in_terminal(&found, vec!["x".into()], Engine::Podman);
        assert_eq!(command.argv.last().unwrap(), "x");
        assert_eq!(
            command.env[0],
            ("DBX_CONTAINER_MANAGER".into(), "podman".into())
        );
    }
}
