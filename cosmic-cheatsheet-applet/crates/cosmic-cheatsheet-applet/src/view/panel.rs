//! The panel button: the applet's key cap.

use cosmic::applet::Context;
use cosmic::iced::Length;
use cosmic::widget;

use crate::app::Message;
use crate::icons;

pub fn button<'a>(applet: &Context) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let symbol = widget::icon(icons::panel()).size(size);
    let button = if applet.is_horizontal() {
        widget::button::custom(widget::container(symbol).center_y(thickness)).padding([0, major])
    } else {
        widget::button::custom(widget::container(symbol).center_x(thickness)).padding([major, 0])
    };
    button.class(cosmic::theme::Button::AppletIcon)
}
