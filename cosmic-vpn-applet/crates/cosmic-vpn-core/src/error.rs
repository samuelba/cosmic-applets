use std::fmt;

/// Why a backend could not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The daemon is not running, or its socket is missing.
    #[error("{0}")]
    NotRunning(String),
    /// The daemon refused this user. `fix`, when set, is a command that grants access.
    #[error("{message}")]
    PermissionDenied { message: String, fix: Option<Fix> },
    /// The daemon answered with an error.
    #[error("{0}")]
    Daemon(String),
    /// The daemon's answer made no sense to the applet.
    #[error("unexpected answer from the daemon: {0}")]
    Protocol(String),
}

/// A command that fixes an [`Error::PermissionDenied`], run with the user's consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What the button says.
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
}

impl fmt::Display for Fix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.program)?;
        for arg in &self.args {
            write!(f, " {arg}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fix_shows_as_a_command_line() {
        let fix = Fix {
            label: "Grant access".into(),
            program: "pkexec".into(),
            args: vec!["tailscale".into(), "set".into(), "--operator=sam".into()],
        };
        assert_eq!(fix.to_string(), "pkexec tailscale set --operator=sam");
    }

    #[test]
    fn errors_show_their_message() {
        assert_eq!(
            Error::NotRunning("no daemon".into()).to_string(),
            "no daemon"
        );
        assert_eq!(
            Error::Protocol("bad json".into()).to_string(),
            "unexpected answer from the daemon: bad json"
        );
    }
}
