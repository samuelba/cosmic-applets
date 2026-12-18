//! What the popup shows, and the pieces its parts are made of.

mod interface;
pub mod panel;
mod secrets;
mod settings;
mod vpn;
mod wifi;

use std::rc::Rc;

use cosmic::Element;
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};
use cosmic_network_core::{InterfaceKind, Overview, Status};

use crate::app::{App, Message, Page, Target};

/// How far list entries sit in from their heading.
const INDENT: f32 = 24.0;
/// The tallest a list grows before it scrolls.
const LIST_HEIGHT: f32 = 280.0;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;
type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

pub fn popup(app: &App) -> El<'_> {
    let page = match app.page {
        Page::Main => main_page(app),
        Page::Settings => settings::page(app),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

fn main_page(app: &App) -> El<'_> {
    let settings = widget::button::icon(icon::from_name("emblem-system-symbolic"))
        .on_press(Message::Page(Page::Settings))
        .into();
    let mut items = vec![heading_row("Network", false, Some(settings))];
    items.extend(settings::update_rows(app));
    if let Some(form) = app.prompts.first() {
        items.push(line());
        items.push(secrets::prompt(form));
    }
    match &app.overview {
        None => items.extend([line(), caption_line("…")]),
        Some(overview) if !overview.running => items.extend([
            line(),
            caption_line("NetworkManager is not running, so there is nothing to show."),
        ]),
        Some(overview) => items.extend(connections(app, overview)),
    }
    if let Some(copied) = &app.copied {
        items.push(line());
        items.push(caption_line(format!("Copied {copied}")));
    }
    items.push(line());
    items.push(
        menu_button(text::body("Network settings…"))
            .on_press(Message::OpenSettings("network"))
            .into(),
    );
    column(items)
}

fn connections<'a>(app: &'a App, overview: &'a Overview) -> Vec<El<'a>> {
    let mut items = Vec::new();
    if let Some(page) = &overview.sign_in {
        items.push(line());
        items.push(
            padded_control(row(vec![
                text::body("This network wants you to sign in.")
                    .width(Length::Fill)
                    .into(),
                widget::button::suggested("Sign in")
                    .on_press(Message::OpenUrl(page.clone()))
                    .into(),
            ]))
            .into(),
        );
    }
    let wired: Vec<_> = overview
        .interfaces
        .iter()
        .filter(|interface| interface.kind == InterfaceKind::Wired)
        .collect();
    if !wired.is_empty() {
        items.push(line());
        for interface in wired {
            items.extend(interface::rows(app, interface));
        }
    }
    items.extend(wifi::section(app, overview));
    items.extend(vpn::section(app, overview));
    if overview.radios != cosmic_network_core::Radios::default() {
        items.push(line());
        items.push(toggle_line(
            "Airplane mode",
            overview.airplane,
            idle(app, &Target::Radios).then(|| -> OnToggle<'a> { Box::new(Message::SetAirplane) }),
        ));
        items.extend(notice(app, &Target::Radios));
    }
    items
}

fn idle(app: &App, target: &Target) -> bool {
    !app.busy.contains_key(target)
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

/// A connection's icon, in the accent color while the connection is up.
fn connection_icon(symbol: icon::Handle, status: Status) -> El<'static> {
    let symbol = icon(symbol).size(16);
    if status == Status::Connected {
        symbol.class(accent_icon()).into()
    } else {
        symbol.into()
    }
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
    column_filled(lines)
}

/// Lines that take the room beside them.
fn column_filled(children: Vec<El<'_>>) -> El<'_> {
    widget::Column::with_children(children)
        .width(Length::Fill)
        .into()
}

/// For what cannot be chosen now.
fn faded(theme: &cosmic::Theme) -> cosmic::iced::Color {
    let mut color: cosmic::iced::Color = theme.cosmic().on_bg_color().into();
    color.a *= 0.5;
    color
}

fn faded_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(faded(theme)),
        ..Default::default()
    }
}

fn faded_icon() -> cosmic::theme::Svg {
    cosmic::theme::Svg::Custom(Rc::new(|theme| cosmic::iced::widget::svg::Style {
        color: Some(faded(theme)),
    }))
}

/// The accent color as the theme gives it for text, so it reads on the popup's background.
fn accent_icon() -> cosmic::theme::Svg {
    cosmic::theme::Svg::Custom(Rc::new(|theme| cosmic::iced::widget::svg::Style {
        color: Some(theme.cosmic().accent_text_color().into()),
    }))
}

/// A choice in an unfolded list, with a check mark on the chosen one.
fn choice<'a>(
    symbol: icon::Handle,
    label: String,
    detail: Option<&str>,
    chosen: bool,
    message: Option<Message>,
) -> El<'a> {
    let symbol = icon(symbol).size(16);
    let label = text::body(label).width(Length::Fill);
    let (symbol, label) = if chosen || message.is_some() {
        (symbol, label)
    } else {
        (
            symbol.class(faded_icon()),
            label.class(cosmic::theme::Text::Custom(faded_text)),
        )
    };
    let mut parts: Vec<El<'a>> = vec![
        space::horizontal().width(INDENT - 8.0).into(),
        symbol.into(),
        label.into(),
    ];
    if let Some(detail) = detail {
        parts.push(text::caption(detail.to_owned()).into());
    }
    if chosen {
        parts.push(named_icon("object-select-symbolic"));
    }
    menu_button(row(parts)).on_press_maybe(message).into()
}

fn toggle_line<'a>(label: &'a str, on: bool, message: Option<OnToggle<'a>>) -> El<'a> {
    padded_control(row(vec![
        text::body(label).width(Length::Fill).into(),
        toggler(on).on_toggle_maybe(message).into(),
    ]))
    .into()
}
