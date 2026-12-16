//! The panel button: one icon for each kind of connection that is up.

use cosmic::applet::Context;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, Row};
use cosmic_network_core::panel::Glyph;

use crate::app::Message;
use crate::icons;

/// The icons side by side, or one over the other in a panel that stands.
pub fn button<'a>(glyphs: &[Glyph], applet: &Context) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let shown = if glyphs.is_empty() {
        &[Glyph::Disconnected]
    } else {
        glyphs
    };
    let icons = shown
        .iter()
        .map(|glyph| widget::icon(icons::glyph(*glyph, size)).size(size).into());
    let spacing = size / 3;
    let button = if applet.is_horizontal() {
        let content = Row::with_children(icons)
            .spacing(spacing)
            .align_y(Alignment::Center);
        widget::button::custom(widget::container(content).center_y(thickness)).padding([0, major])
    } else {
        let content = Column::with_children(icons)
            .spacing(spacing)
            .align_x(Alignment::Center);
        widget::button::custom(widget::container(content).center_x(thickness)).padding([major, 0])
    };
    button.class(cosmic::theme::Button::AppletIcon)
}
