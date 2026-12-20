use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Error {
    /// Nothing listens: the engine is not installed, not running, or its socket is off.
    #[error("{0}")]
    Missing(String),
    /// The socket is there, but this user may not use it.
    #[error("{0}")]
    Denied(String),
    #[error("The engine does not answer: {0}")]
    Unreachable(String),
    #[error("The engine answered {status}: {reason}")]
    Status { status: u16, reason: String },
    #[error("The engine's answer makes no sense: {0}")]
    Protocol(String),
    #[error("{0}")]
    Service(String),
}

impl Error {
    /// Whether trying again is pointless until the user changes something.
    pub fn needs_user(&self) -> bool {
        matches!(self, Self::Missing(_) | Self::Denied(_))
    }
}
