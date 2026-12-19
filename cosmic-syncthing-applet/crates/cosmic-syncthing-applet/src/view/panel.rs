//! The panel button: one status icon for all servers, or one for each.

use std::rc::Rc;

use cosmic::Element;
use cosmic::applet::Context;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, Row};
use cosmic_syncthing_core::Status;

use crate::app::Message;
use crate::icons::{self, Tint};

/// The icons side by side, or one over the other in a panel that stands. In a panel that lies,
/// `extra` follows them.
pub fn button<'a>(
    statuses: &[Status],
    extra: Option<&str>,
    colored: bool,
    applet: &Context,
) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let icon = |status: Status| -> Element<'a, Message> {
        let symbol = widget::icon(icons::status(status)).size(size);
        match icons::tint(status).filter(|_| colored) {
            Some(tint) => symbol.class(tinted(tint)).into(),
            None => symbol.into(),
        }
    };
    let spacing = size / 3;
    let button = if applet.is_horizontal() {
        let mut parts: Vec<Element<'a, Message>> = statuses.iter().map(|s| icon(*s)).collect();
        if let Some(extra) = extra {
            parts.push(applet.text(extra.to_owned()).into());
        }
        let content = Row::with_children(parts)
            .spacing(spacing)
            .align_y(Alignment::Center);
        widget::button::custom(widget::container(content).center_y(thickness)).padding([0, major])
    } else {
        let content = Column::with_children(statuses.iter().map(|s| icon(*s)))
            .spacing(spacing)
            .align_x(Alignment::Center);
        widget::button::custom(widget::container(content).center_x(thickness)).padding([major, 0])
    };
    button.class(cosmic::theme::Button::AppletIcon)
}

fn tinted(tint: Tint) -> cosmic::theme::Svg {
    cosmic::theme::Svg::Custom(Rc::new(move |theme| cosmic::iced::widget::svg::Style {
        color: Some(icons::color(theme, tint)),
    }))
}
