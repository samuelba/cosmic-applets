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

/// Which of the theme's colors a state is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Success,
    Blue,
    Warning,
    Destructive,
}

/// The color for `status`, or none for one that needs nothing from the user.
pub fn tint(status: Status) -> Option<Tint> {
    match status {
        Status::Idle => Some(Tint::Success),
        Status::Syncing | Status::Scanning => Some(Tint::Blue),
        Status::Paused => None,
        Status::Disconnected | Status::Unreachable => Some(Tint::Warning),
        Status::Error => Some(Tint::Destructive),
    }
}

/// The theme's version of the color that reads well on its background.
pub fn color(theme: &cosmic::Theme, tint: Tint) -> cosmic::iced::Color {
    let cosmic = theme.cosmic();
    match tint {
        Tint::Success => cosmic.success_text_color(),
        // The palette's blue for this theme, as the accent is often not blue.
        Tint::Blue => cosmic.palette.accent_indigo,
        Tint::Warning => cosmic.warning_text_color(),
        Tint::Destructive => cosmic.destructive_text_color(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_state_has_its_color() {
        assert_eq!(tint(Status::Idle), Some(Tint::Success));
        assert_eq!(tint(Status::Syncing), Some(Tint::Blue));
        assert_eq!(tint(Status::Scanning), Some(Tint::Blue));
        assert_eq!(tint(Status::Paused), None);
        assert_eq!(tint(Status::Disconnected), Some(Tint::Warning));
        assert_eq!(tint(Status::Unreachable), Some(Tint::Warning));
        assert_eq!(tint(Status::Error), Some(Tint::Destructive));
    }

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
