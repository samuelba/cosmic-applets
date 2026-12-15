//! What the applet draws: the panel button and the popup's pages.

pub mod chart;
mod hero;
mod main;
pub use hero::SKY_SIZE;
pub mod panel;
mod settings;

use cosmic::Element;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};

use crate::app::Message;
use crate::icons::{self, Glyph};
use crate::model::{Model, Page};

/// How far list entries sit in from their heading.
const INDENT: f32 = 16.0;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;

pub fn popup(model: &Model) -> El<'_> {
    let page = match model.page {
        Page::Main => main::page(model),
        Page::Settings => settings::page(model),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

fn column(children: Vec<El<'_>>) -> El<'_> {
    widget::Column::with_children(children).into()
}

fn row(children: Vec<El<'_>>) -> Row<'_> {
    Row::with_children(children)
        .spacing(8)
        .align_y(Alignment::Center)
}

fn named_icon(name: &str) -> El<'static> {
    icon::from_name(name.to_owned()).size(16).icon().into()
}

fn glyph(glyph: Glyph, size: u16) -> El<'static> {
    widget::icon(icons::glyph(glyph)).size(size).into()
}

fn rule<'a>() -> El<'a> {
    padded_control(divider::horizontal::default()).into()
}

fn heading_row<'a>(title: &'a str, back: bool, trailing: Option<El<'a>>) -> El<'a> {
    let mut parts: Vec<El<'a>> = Vec::new();
    if back {
        parts.push(
            widget::button::icon(icon::from_name("go-previous-symbolic"))
                .on_press(Message::Page(Page::Main))
                .into(),
        );
    }
    parts.push(text::heading(title).width(Length::Fill).into());
    if let Some(trailing) = trailing {
        parts.push(trailing);
    }
    padded_control(row(parts)).into()
}

fn caption_line(message: impl Into<String>) -> El<'static> {
    padded_control(text::caption(message.into()).width(Length::Fill)).into()
}

fn indented<'a>(content: impl Into<El<'a>>) -> El<'a> {
    row(vec![
        space::horizontal().width(INDENT).into(),
        content.into(),
    ])
    .into()
}

/// A row that folds a list open: a label, what is chosen, and an arrow.
fn expander(label: &str, value: String, open: bool, message: Message) -> El<'_> {
    menu_button(row(vec![
        text::body(label).into(),
        text::caption(value)
            .width(Length::Fill)
            .align_x(Alignment::End)
            .into(),
        named_icon(if open {
            "go-down-symbolic"
        } else {
            "go-next-symbolic"
        }),
    ]))
    .on_press(message)
    .into()
}

/// A choice in an unfolded list, with a check mark on the chosen one.
fn choice<'a>(label: impl Into<String>, chosen: bool, message: Message) -> El<'a> {
    menu_button(row(vec![
        space::horizontal().width(INDENT).into(),
        text::body(label.into()).width(Length::Fill).into(),
        if chosen {
            named_icon("object-select-symbolic")
        } else {
            space::horizontal().width(16).into()
        },
    ]))
    .on_press(message)
    .into()
}

fn toggle_line<'a>(label: &'a str, on: bool, message: impl Fn(bool) -> Message + 'a) -> El<'a> {
    padded_control(row(vec![
        text::body(label).width(Length::Fill).into(),
        toggler(on).on_toggle(message).into(),
    ]))
    .into()
}
