//! The panel button: the applet's icon, and how many containers run beside it.

use cosmic::Element;
use cosmic::applet::Context;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, Row};

use super::tinted;
use crate::app::Message;
use crate::icons::{self, Look};

/// The icon, with `count` beside it in a panel that lies, or under it in one that stands. A
/// count of nothing is left out.
pub fn button<'a>(
    look: Look,
    count: Option<usize>,
    colored: bool,
    applet: &Context,
) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let symbol = widget::icon(icons::panel(look)).size(size);
    let symbol: Element<'a, Message> = match icons::panel_tint(look).filter(|_| colored) {
        Some(tint) => symbol.class(tinted(tint)).into(),
        None => symbol.into(),
    };
    let mut parts = vec![symbol];
    if let Some(count) = count.filter(|count| *count > 0) {
        parts.push(applet.text(count.to_string()).into());
    }
    let spacing = size / 4;
    let button = if applet.is_horizontal() {
        let content = Row::with_children(parts)
            .spacing(spacing)
            .align_y(Alignment::Center);
        widget::button::custom(widget::container(content).center_y(thickness)).padding([0, major])
    } else {
        let content = Column::with_children(parts)
            .spacing(spacing)
            .align_x(Alignment::Center);
        widget::button::custom(widget::container(content).center_x(thickness)).padding([major, 0])
    };
    button.class(cosmic::theme::Button::AppletIcon)
}
