use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Error {
    #[error("Syncthing does not answer: {0}")]
    Unreachable(String),
    #[error("Syncthing refused the API key.")]
    Unauthorized,
    /// The server's certificate is neither trusted nor the pinned one.
    #[error("The server's certificate is not trusted.")]
    Untrusted {
        /// SHA-256 of the certificate the server showed, as colon-separated hex.
        fingerprint: String,
    },
    #[error("Syncthing answered {status}: {reason}")]
    Status { status: u16, reason: String },
    #[error("Syncthing's answer makes no sense: {0}")]
    Protocol(String),
    #[error("There is no API key for this server.")]
    NoKey,
    #[error("{0}")]
    Service(String),
}

impl Error {
    /// Whether the user has to change something before trying again helps.
    pub fn needs_user(&self) -> bool {
        matches!(
            self,
            Self::Unauthorized | Self::Untrusted { .. } | Self::NoKey
        )
    }
}
