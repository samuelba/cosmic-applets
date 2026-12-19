//! What the popup shows, and the pieces its parts are made of.

mod form;
pub mod panel;
mod server;
mod settings;

use cosmic::Element;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};

use crate::app::{App, Message, Page, Target};

/// How far list entries sit in from their heading.
const INDENT: f32 = 24.0;
/// The tallest a list grows before it scrolls.
const LIST_HEIGHT: f32 = 320.0;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;
type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

pub fn popup(app: &App) -> El<'_> {
    let page = match &app.page {
        Page::Main => main_page(app),
        Page::Settings => settings::page(app),
        Page::Server => form::page(app),
        Page::Folders(server) => settings::folders_page(app, server),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

fn main_page(app: &App) -> El<'_> {
    let settings = widget::button::icon(icon::from_name("emblem-system-symbolic"))
        .on_press(Message::Page(Page::Settings))
        .into();
    let mut items = vec![heading_row("Syncthing", None, Some(settings))];
    items.extend(settings::update_rows(app));
    let shown = app.shown_servers();
    if shown.is_empty() {
        items.push(line());
        items.push(caption_line(if app.config.servers.is_empty() {
            "No Syncthing server is set up yet."
        } else {
            "All servers are turned off."
        }));
        items.push(
            padded_control(
                widget::button::standard("Add a server").on_press(Message::EditServer(None)),
            )
            .into(),
        );
    }
    let several = shown.len() > 1;
    for (config, runtime) in shown {
        items.push(line());
        items.extend(server::section(app, config, runtime, several));
    }
    column(items)
}

fn idle(app: &App, target: &Target) -> bool {
    !app.is_busy(target)
}

/// Why the last action on `target` did not work.
fn notice(app: &App, target: &Target) -> Option<El<'static>> {
    let message = app.notices.get(target)?;
    Some(
        padded_control(row(vec![
            named_icon("dialog-warning-symbolic"),
            text::caption(message.clone()).width(Length::Fill).into(),
            widget::button::icon(icon::from_name("window-close-symbolic"))
                .extra_small()
                .on_press(Message::Dismiss(target.clone()))
                .into(),
        ]))
        .into(),
    )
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

/// A list that scrolls once it gets long.
fn list(children: Vec<El<'_>>) -> El<'_> {
    widget::container(widget::scrollable(column(children)))
        .max_height(LIST_HEIGHT)
        .into()
}

fn named_icon(name: &str) -> El<'static> {
    icon::from_name(name.to_owned()).size(16).icon().into()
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

fn toggle_line<'a>(label: &'a str, on: bool, message: Option<OnToggle<'a>>) -> El<'a> {
    padded_control(row(vec![
        text::body(label).width(Length::Fill).into(),
        toggler(on).on_toggle_maybe(message).into(),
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
