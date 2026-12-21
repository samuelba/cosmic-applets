//! What the popup shows, and the pieces its parts are made of.

mod history;
mod items;
mod menu_row;
pub mod panel;
mod settings;

use cosmic::Element;
use cosmic::applet::padded_control;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};
use cosmic_command_core::Tint;

use crate::app::{App, Message, Page};
use crate::icons;

use menu_row::menu_row;

/// How far the items of an unfolded submenu sit in.
const INDENT: f32 = 24.0;
/// The shortcut's menu is as wide as the popup, and no taller than it may be.
const OVERLAY_WIDTH: f32 = 360.0;
const OVERLAY_HEIGHT: f32 = 1000.0;
/// The size of the items' icons.
const ICON: u16 = 16;

type El<'a> = Element<'a, Message>;
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;
type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

pub fn popup(app: &App) -> El<'_> {
    let page = match &app.page {
        Page::Main => items::page(app),
        Page::Settings => settings::page(app),
        Page::History => history::page(app),
        Page::Output => history::output_page(app),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

/// The shortcut's menu: the popup's card by the panel, over a faint shade that closes it when
/// clicked.
pub fn overlay(app: &App) -> El<'_> {
    use cosmic::applet::cosmic_panel_config::PanelAnchor;
    let card = widget::container(popup(app))
        .width(Length::Fixed(OVERLAY_WIDTH))
        .max_height(OVERLAY_HEIGHT)
        .style(|theme: &cosmic::Theme| {
            let cosmic = theme.cosmic();
            widget::container::Style {
                text_color: Some(cosmic.on_bg_color().into()),
                icon_color: Some(cosmic.on_bg_color().into()),
                background: Some(Background::Color(cosmic.bg_color().into())),
                border: Border {
                    radius: cosmic.corner_radii.radius_m.into(),
                    width: 1.0,
                    color: cosmic.bg_divider().into(),
                },
                ..widget::container::Style::default()
            }
        });
    let (x, y) = match app.panel_anchor() {
        PanelAnchor::Top => (Alignment::Center, Alignment::Start),
        PanelAnchor::Bottom => (Alignment::Center, Alignment::End),
        PanelAnchor::Left => (Alignment::Start, Alignment::Center),
        PanelAnchor::Right => (Alignment::End, Alignment::Center),
    };
    let placed = widget::container(widget::mouse_area(card).on_press(Message::Ignore))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(8)
        .align_x(x)
        .align_y(y)
        .style(|_| widget::container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.15))),
            ..widget::container::Style::default()
        });
    widget::mouse_area(placed)
        .on_press(Message::TogglePopup)
        .into()
}

/// What came of the last use of the item `id`, with a button to its output when it wrote some.
fn note(app: &App, id: &str) -> Option<El<'static>> {
    let note = app.notes.get(id)?;
    let symbol = if note.problem {
        "dialog-warning-symbolic"
    } else {
        "emblem-ok-symbolic"
    };
    let tint = if note.problem {
        Tint::Destructive
    } else {
        Tint::Success
    };
    let mut parts = vec![
        tinted_icon(symbol, Some(tint)),
        text::caption(note.text.clone()).width(Length::Fill).into(),
    ];
    if let Some(run) = &note.run {
        parts.push(
            widget::button::text("Output")
                .on_press(Message::ShowOutput(run.clone()))
                .into(),
        );
    }
    parts.push(
        widget::button::icon(icon::from_name("window-close-symbolic"))
            .extra_small()
            .on_press(Message::Dismiss(id.to_owned()))
            .into(),
    );
    Some(padded_control(row(parts)).into())
}

/// A line with an icon and a button that closes it.
fn dismissable(symbol: &str, message: String, dismiss: Message) -> El<'static> {
    padded_control(row(vec![
        tinted_icon(symbol, Some(Tint::Warning)),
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
    icon::from_name(name.to_owned()).size(ICON).icon().into()
}

/// A symbolic icon of the theme, painted in `tint`.
fn tinted_icon(name: &str, tint: Option<Tint>) -> El<'static> {
    icons::tinted_icon(name, tint, ICON)
}

pub use icons::tinted;

/// A small button with an icon and a tooltip, which does nothing while `message` is `None`.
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

/// The title of a page, with a button back when there is a page to go back to.
fn heading_row(title: String, back: bool, trailing: Option<El<'_>>) -> El<'_> {
    let mut parts: Vec<El<'_>> = Vec::new();
    if back {
        parts.push(
            widget::button::icon(icon::from_name("go-previous-symbolic"))
                .on_press(Message::Back)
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

fn section_heading(title: impl Into<String>) -> El<'static> {
    padded_control(text::caption_heading(title.into()).width(Length::Fill)).into()
}

fn indented<'a>(content: impl Into<El<'a>>, depth: usize) -> El<'a> {
    if depth == 0 {
        return content.into();
    }
    #[allow(clippy::cast_precision_loss)]
    let width = INDENT * depth as f32;
    row(vec![
        space::horizontal().width(width).into(),
        content.into(),
    ])
    .spacing(0)
    .into()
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
