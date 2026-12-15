//! Why a forecast or a place could not be fetched.

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The service could not be reached.
    #[error("cannot reach {service}: {reason}")]
    Network { service: String, reason: String },
    /// The service answered with an error.
    #[error("{service} answered {status}{}", detail(.reason))]
    Status {
        service: String,
        status: u16,
        reason: String,
    },
    /// The answer is not what the service usually sends.
    #[error("cannot read the answer of {service}: {reason}")]
    Parse { service: String, reason: String },
    /// The service has no forecast for the place.
    #[error("{0}")]
    NoData(String),
    /// The work stopped before it ended.
    #[error("{0}")]
    Interrupted(String),
}

fn detail(reason: &str) -> String {
    if reason.is_empty() {
        String::new()
    } else {
        format!(": {reason}")
    }
}

impl Error {
    pub fn parse(service: &str, reason: impl std::fmt::Display) -> Self {
        Self::Parse {
            service: service.to_owned(),
            reason: reason.to_string(),
        }
    }

    /// Whether the machine seems to be offline, rather than the service broken.
    pub fn is_offline(&self) -> bool {
        matches!(self, Self::Network { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_read_well() {
        let status = Error::Status {
            service: "MeteoSwiss".into(),
            status: 404,
            reason: "PLZ not found".into(),
        };
        assert_eq!(status.to_string(), "MeteoSwiss answered 404: PLZ not found");
        let bare = Error::Status {
            service: "Open-Meteo".into(),
            status: 500,
            reason: String::new(),
        };
        assert_eq!(bare.to_string(), "Open-Meteo answered 500");
        assert_eq!(
            Error::parse("Open-Meteo", "no hours").to_string(),
            "cannot read the answer of Open-Meteo: no hours"
        );
        assert!(!status.is_offline());
        assert!(
            Error::Network {
                service: "MeteoSwiss".into(),
                reason: "timed out".into()
            }
            .is_offline()
        );
    }
}
