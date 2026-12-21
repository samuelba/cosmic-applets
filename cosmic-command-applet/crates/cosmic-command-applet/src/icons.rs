//! The applet's own icons: a menu under a prompt in the panel, with a dot while commands run and
//! a mark when one failed.

use cosmic::widget::icon;
use cosmic_command_core::Tint;

const IDLE: &[u8] = include_bytes!("../icons/idle-symbolic.svg");
const RUNNING: &[u8] = include_bytes!("../icons/running-symbolic.svg");
const FAILED: &[u8] = include_bytes!("../icons/failed-symbolic.svg");

/// How the panel's icon looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A command failed while the menu was closed, and the menu was not opened since.
    Failed,
    /// Commands run.
    Running,
    Idle,
}

fn svg(look: Look) -> &'static [u8] {
    match look {
        Look::Idle => IDLE,
        Look::Running => RUNNING,
        Look::Failed => FAILED,
    }
}

/// The panel's icon: the applet's own for `look`, or the one the user chose, which shows no look.
pub fn panel(look: Look, chosen: &str) -> icon::Handle {
    let chosen = chosen.trim();
    if chosen.is_empty() {
        icon::from_svg_bytes(svg(look)).symbolic(true)
    } else {
        icon::from_name(chosen).handle()
    }
}

/// The panel's color for `look`, or none for one that needs nothing from the user.
pub fn panel_tint(look: Look) -> Option<Tint> {
    match look {
        Look::Failed => Some(Tint::Destructive),
        Look::Running | Look::Idle => None,
    }
}

/// The theme's version of the color that reads well on its background.
pub fn color(theme: &cosmic::Theme, tint: Tint) -> cosmic::iced::Color {
    let cosmic = theme.cosmic();
    match tint {
        Tint::Accent => cosmic.accent_text_color(),
        Tint::Success => cosmic.success_text_color(),
        Tint::Warning => cosmic.warning_text_color(),
        Tint::Destructive => cosmic.destructive_text_color(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_look_has_its_own_icon() {
        let looks = [Look::Idle, Look::Running, Look::Failed];
        for (i, a) in looks.iter().enumerate() {
            assert!(std::str::from_utf8(svg(*a)).unwrap().starts_with("<svg"));
            for b in &looks[i + 1..] {
                assert_ne!(svg(*a), svg(*b));
            }
        }
        assert_eq!(panel_tint(Look::Failed), Some(Tint::Destructive));
        assert_eq!(panel_tint(Look::Running), None);
    }
}
