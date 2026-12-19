//! The status icons, drawn for this applet so that each state has its own shape.

use cosmic::widget::icon;
use cosmic_syncthing_core::Status;

const IDLE: &[u8] = include_bytes!("../icons/idle-symbolic.svg");
const SYNCING: &[u8] = include_bytes!("../icons/syncing-symbolic.svg");
const PAUSED: &[u8] = include_bytes!("../icons/paused-symbolic.svg");
const OFFLINE: &[u8] = include_bytes!("../icons/offline-symbolic.svg");
const ERROR: &[u8] = include_bytes!("../icons/error-symbolic.svg");

fn svg(status: Status) -> &'static [u8] {
    match status {
        Status::Idle => IDLE,
        Status::Syncing | Status::Scanning => SYNCING,
        Status::Paused => PAUSED,
        Status::Disconnected | Status::Unreachable => OFFLINE,
        Status::Error => ERROR,
    }
}

pub fn status(status: Status) -> icon::Handle {
    icon::from_svg_bytes(svg(status)).symbolic(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_and_offline_look_different() {
        assert_ne!(svg(Status::Error), svg(Status::Unreachable));
        assert_eq!(svg(Status::Scanning), svg(Status::Syncing));
        assert_eq!(svg(Status::Disconnected), svg(Status::Unreachable));
        for status in [Status::Idle, Status::Paused, Status::Error] {
            assert!(
                std::str::from_utf8(svg(status))
                    .unwrap()
                    .starts_with("<svg")
            );
        }
    }
}
