//! The panel button: the weather's icon and the pieces the user chose.

use cosmic::Element;
use cosmic::applet::Context;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, Row};

use crate::app::Message;
use crate::config::PanelItem;
use crate::icons;
use crate::model::Model;
use crate::panel::{Mark, Piece, pieces};

fn mark<'a>(mark: Mark, size: u16) -> Element<'a, Message> {
    match mark {
        Mark::Condition(condition, night) => {
            // The coloured icon reads better a little larger than a symbolic one.
            let size = size + size / 4;
            widget::icon(icons::condition(condition, night))
                .size(size)
                .into()
        }
        Mark::Glyph(glyph) => widget::icon(icons::glyph(glyph))
            .size(size - size / 8)
            .into(),
    }
}

fn piece<'a>(piece: Piece, size: u16, applet: &Context) -> Element<'a, Message> {
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    if let Some(shown) = piece.mark {
        parts.push(mark(shown, size));
    }
    if !piece.text.is_empty() {
        parts.push(applet.text(piece.text).into());
    }
    Row::with_children(parts)
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

/// What a panel shows: everything in a row when it lies, the icon over the temperature when
/// it stands.
pub fn button<'a>(model: &Model, applet: &Context) -> widget::Button<'a, Message> {
    let (size, _) = applet.suggested_size(true);
    let (major, minor) = applet.suggested_padding(true);
    let thickness = Length::Fixed(f32::from(size + 2 * minor));
    let shown = pieces(model);
    if applet.is_horizontal() {
        let parts = shown.into_iter().map(|part| piece(part, size, applet));
        let content = Row::with_children(parts)
            .spacing(8)
            .align_y(Alignment::Center);
        return widget::button::custom(widget::container(content).center_y(thickness))
            .padding([0, major])
            .class(cosmic::theme::Button::AppletIcon);
    }
    let parts = shown
        .into_iter()
        .filter(|part| matches!(part.item, PanelItem::Icon | PanelItem::Temperature))
        .map(|part| piece(part, size, applet));
    let content = Column::with_children(parts)
        .spacing(2)
        .align_x(Alignment::Center);
    widget::button::custom(widget::container(content).center_x(thickness))
        .padding([major, 0])
        .class(cosmic::theme::Button::AppletIcon)
}
