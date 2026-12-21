//! The applet's own icons: a key cap beside a list in the panel, and a dot for a changed entry.

use std::rc::Rc;

use cosmic::widget::icon;

const PANEL: &[u8] = include_bytes!("../icons/panel-symbolic.svg");
const MODIFIED: &[u8] = include_bytes!("../icons/modified-symbolic.svg");

pub fn panel() -> icon::Handle {
    icon::from_svg_bytes(PANEL).symbolic(true)
}

pub fn modified() -> icon::Handle {
    icon::from_svg_bytes(MODIFIED).symbolic(true)
}

/// Which of the theme's colors a thing is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Accent,
    Success,
    Warning,
    Destructive,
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

/// The svg style that paints a symbolic icon in `tint`.
pub fn tinted(tint: Tint) -> cosmic::theme::Svg {
    cosmic::theme::Svg::Custom(Rc::new(move |theme| cosmic::iced::widget::svg::Style {
        color: Some(color(theme, tint)),
    }))
}
