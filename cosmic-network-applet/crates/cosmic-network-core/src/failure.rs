//! Why a connection did not come up, in words.

/// Why something asked of NetworkManager did not work.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("NetworkManager is not running.")]
    NotRunning,
    /// This user may not do that.
    #[error("You are not allowed to change this.")]
    Denied,
    /// The connection did not come up.
    #[error("{message}")]
    Activation {
        message: String,
        /// The other side refused the user name or the password.
        login: bool,
    },
    /// Another connection took its place, or the user ended it: nothing to report.
    #[error("The connection was replaced or ended.")]
    Replaced,
    #[error("{0}")]
    Failed(String),
}

/// `NMActiveConnectionStateReason`: the login failed.
pub const LOGIN_FAILED: u32 = 10;
/// `NMActiveConnectionStateReason`: the device went down, so its own reason says more.
const DEVICE_DISCONNECTED: u32 = 3;

/// Turns the reason an active connection ended with, and the last one its device gave, into an
/// [`Error`].
pub fn explain(reason: u32, device_reason: Option<u32>) -> Error {
    let activation = |message: &str, login: bool| Error::Activation {
        message: message.to_owned(),
        login,
    };
    if matches!(reason, 0 | 1 | DEVICE_DISCONNECTED)
        && let Some(device_reason) = device_reason
    {
        return explain_device(device_reason);
    }
    match reason {
        2 => Error::Replaced,
        DEVICE_DISCONNECTED => activation("The interface was disconnected.", false),
        4 => activation("The VPN service stopped.", false),
        5 => activation("The VPN sent an invalid IP configuration.", false),
        6 => activation("The connection timed out.", false),
        7 => activation("The VPN service did not start in time.", false),
        8 => activation("The VPN service could not start.", false),
        9 => activation("The password is missing.", false),
        LOGIN_FAILED => activation("The user name or password was refused.", true),
        11 => activation("The profile was deleted.", false),
        12 => activation("A connection it depends on failed.", false),
        14 => activation("The interface is gone.", false),
        _ => activation("The connection failed.", false),
    }
}

fn explain_device(reason: u32) -> Error {
    let (message, login) = match reason {
        // The user disconnected it, or another profile was chosen.
        39 | 60 => return Error::Replaced,
        4 => (
            "The interface could not be set up with this profile.",
            false,
        ),
        5 | 6 => ("No IP address could be set up.", false),
        7 => ("The password is missing or wrong.", false),
        8 | 10 | 11 => (
            "The network did not accept the connection. Check the password.",
            true,
        ),
        9 => ("The Wi-Fi settings of this profile do not work.", false),
        15..=17 => ("The network gave no IP address.", false),
        36 => ("The interface is gone.", false),
        37 => ("The computer went to sleep.", false),
        38 => ("The profile was deleted.", false),
        40 => ("The cable is unplugged.", false),
        50 | 54 => ("A connection it depends on failed.", false),
        53 => ("The Wi-Fi network is not in range.", false),
        64 => ("The IP address is already in use.", false),
        _ => ("The connection failed.", false),
    };
    Error::Activation {
        message: message.to_owned(),
        login,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(error: &Error) -> String {
        error.to_string()
    }

    #[test]
    fn a_device_knows_more_than_its_connection() {
        assert_eq!(
            message(&explain(DEVICE_DISCONNECTED, Some(40))),
            "The cable is unplugged."
        );
        assert_eq!(
            message(&explain(DEVICE_DISCONNECTED, None)),
            "The interface was disconnected."
        );
        // A VPN's own reason stands, whatever its device says.
        assert_eq!(
            message(&explain(LOGIN_FAILED, Some(5))),
            "The user name or password was refused."
        );
    }

    #[test]
    fn choosing_another_profile_is_no_failure() {
        assert_eq!(explain(2, None), Error::Replaced);
        assert_eq!(explain(DEVICE_DISCONNECTED, Some(60)), Error::Replaced);
        assert_eq!(explain(DEVICE_DISCONNECTED, Some(39)), Error::Replaced);
    }

    #[test]
    fn a_refused_login_says_so() {
        for (reason, device) in [(LOGIN_FAILED, None), (3, Some(8))] {
            assert!(
                matches!(
                    explain(reason, device),
                    Error::Activation { login: true, .. }
                ),
                "{reason} {device:?}"
            );
        }
        // A question that the user canceled ends with the second and the third.
        for (reason, device) in [(6, None), (9, None), (3, Some(7))] {
            assert!(matches!(
                explain(reason, device),
                Error::Activation { login: false, .. }
            ));
        }
    }

    #[test]
    fn every_reason_has_words() {
        for reason in 0..20 {
            assert!(!message(&explain(reason, None)).is_empty());
        }
        for reason in 0..90 {
            assert!(!message(&explain(DEVICE_DISCONNECTED, Some(reason))).is_empty());
        }
    }
}
