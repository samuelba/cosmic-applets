//! What the popup shows, and the pieces its parts are made of.

mod list;
mod menu_row;
pub mod panel;
mod settings;

use std::rc::Rc;

use cosmic::Element;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};

use crate::app::{App, Message, Page, Target};
use crate::icons::{self, Tint};

pub use list::detail;
use menu_row::menu_row;

/// How far list entries sit in from their heading.
const INDENT: f32 = 24.0;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;
type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

pub fn popup(app: &App) -> El<'_> {
    let page = match &app.page {
        Page::Main => list::page(app),
        Page::Settings => settings::page(app),
        Page::Listed => settings::listed_page(app),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

/// What came of the last action on `target`.
fn note(app: &App, target: &Target) -> Option<El<'static>> {
    let note = app.notes.get(target)?;
    let symbol = if note.problem {
        "dialog-warning-symbolic"
    } else {
        "emblem-ok-symbolic"
    };
    Some(dismissable(
        symbol,
        note.text.clone(),
        Message::Dismiss(target.clone()),
    ))
}

/// A line with an icon and a button that closes it.
fn dismissable(symbol: &str, message: String, dismiss: Message) -> El<'static> {
    padded_control(row(vec![
        named_icon(symbol),
        text::caption(message).width(Length::Fill).into(),
        widget::button::icon(icon::from_name("window-close-symbolic"))
            .extra_small()
            .on_press(dismiss)
            .into(),
    ]))
    .into()
}

fn line() -> El<'static> {
    padded_control(divider::horizontal::default()).into()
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

/// The svg style that paints a symbolic icon in `tint`.
pub fn tinted(tint: Tint) -> cosmic::theme::Svg {
    cosmic::theme::Svg::Custom(Rc::new(move |theme| cosmic::iced::widget::svg::Style {
        color: Some(icons::color(theme, tint)),
    }))
}

/// A dot for something that is up or not, in its color.
fn dot(up: bool, tint: Option<Tint>) -> El<'static> {
    let symbol = widget::icon(icons::dot(up)).size(16);
    match tint {
        Some(tint) => symbol.class(tinted(tint)).into(),
        None => symbol.into(),
    }
}

/// A small button with an icon, which does nothing while `message` is `None`.
fn icon_button(name: &str, tooltip: &'static str, message: Option<Message>) -> El<'static> {
    widget::tooltip(
        widget::button::icon(icon::from_name(name.to_owned()))
            .extra_small()
            .on_press_maybe(message),
        text::caption(tooltip),
        widget::tooltip::Position::Bottom,
    )
    .into()
}

fn heading_row<'a>(title: &'a str, back: Option<Page>, trailing: Option<El<'a>>) -> El<'a> {
    let mut parts: Vec<El<'a>> = Vec::new();
    if let Some(page) = back {
        parts.push(
            widget::button::icon(icon::from_name("go-previous-symbolic"))
                .on_press(Message::Page(page))
                .into(),
        );
    }
    parts.push(text::heading(title).width(Length::Fill).into());
    parts.extend(trailing);
    padded_control(row(parts)).into()
}

fn caption_line(message: impl Into<String>) -> El<'static> {
    padded_control(text::caption(message.into()).width(Length::Fill)).into()
}

fn section_heading(title: &'static str) -> El<'static> {
    padded_control(text::caption_heading(title).width(Length::Fill)).into()
}

fn indented<'a>(content: impl Into<El<'a>>) -> El<'a> {
    row(vec![
        space::horizontal().width(INDENT).into(),
        content.into(),
    ])
    .spacing(0)
    .into()
}

fn arrow(open: bool) -> El<'static> {
    named_icon(if open {
        "go-down-symbolic"
    } else {
        "go-next-symbolic"
    })
}

/// A name over a smaller line about it.
fn two_lines(title: String, detail: String) -> El<'static> {
    let mut lines: Vec<El<'static>> = vec![text::body(title).into()];
    if !detail.is_empty() {
        lines.push(text::caption(detail).into());
    }
    widget::Column::with_children(lines)
        .width(Length::Fill)
        .into()
}

fn toggle_line<'a>(label: &'a str, on: bool, message: OnToggle<'a>) -> El<'a> {
    padded_control(row(vec![
        text::body(label).width(Length::Fill).into(),
        toggler(on).on_toggle(message).into(),
    ]))
    .into()
}

/// A heading that folds what is under it.
fn fold_heading<'a>(title: String, open: bool, message: Message) -> El<'a> {
    menu_button(row(vec![
        text::body(title).width(Length::Fill).into(),
        arrow(open),
    ]))
    .on_press(message)
    .into()
}
