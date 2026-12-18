//! The panel button: one icon for each kind of connection that is up.

use cosmic::Element;
use cosmic::applet::Context;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, Row};
use cosmic_network_core::panel::Glyph;

use crate::app::Message;
use crate::icons;

/// The icons side by side, or one over the other in a panel that stands. In a panel that lies,
/// `wifi_name` follows the Wi-Fi icon.
pub fn button<'a>(
    glyphs: &[Glyph],
    wifi_name: Option<&str>,
    applet: &Context,
) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let shown = if glyphs.is_empty() {
        &[Glyph::Disconnected]
    } else {
        glyphs
    };
    let icon = |glyph: Glyph| -> Element<'a, Message> {
        widget::icon(icons::glyph(glyph, size)).size(size).into()
    };
    let spacing = size / 3;
    let button = if applet.is_horizontal() {
        let parts = shown.iter().map(|glyph| match (glyph, wifi_name) {
            (Glyph::Wifi(..), Some(name)) => {
                Row::with_children([icon(*glyph), applet.text(name.to_owned()).into()])
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into()
            }
            _ => icon(*glyph),
        });
        let content = Row::with_children(parts)
            .spacing(spacing)
            .align_y(Alignment::Center);
        widget::button::custom(widget::container(content).center_y(thickness)).padding([0, major])
    } else {
        let content = Column::with_children(shown.iter().map(|glyph| icon(*glyph)))
            .spacing(spacing)
            .align_x(Alignment::Center);
        widget::button::custom(widget::container(content).center_x(thickness)).padding([major, 0])
    };
    button.class(cosmic::theme::Button::AppletIcon)
}
