//! What the popup shows, and the pieces its parts are made of.

mod edit;
mod list;
mod menu_row;
pub mod panel;
mod settings;

use cosmic::Element;
use cosmic::applet::padded_control;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, divider, icon, space, text, toggler};
use cosmic_cheatsheet_core::{Binding, Keys, names};

use crate::app::{App, Draft, Message, POPUP_WIDTH, Page};
use crate::icons::{self, Tint};

use menu_row::menu_row;

/// How far the bindings of an unfolded entry sit in.
const INDENT: f32 = 24.0;
const OVERLAY_HEIGHT: f32 = 1000.0;
const ICON: u16 = 16;

type El<'a> = Element<'a, Message>;

pub fn search_id() -> widget::Id {
    widget::Id::new("search")
}

pub fn draft_id() -> widget::Id {
    widget::Id::new("keys")
}
type Row<'a> = widget::Row<'a, Message, cosmic::Theme, cosmic::Renderer>;
type OnToggle<'a> = Box<dyn Fn(bool) -> Message + 'a>;

pub fn popup(app: &App) -> El<'_> {
    let page = match &app.page {
        Page::Main => list::page(app),
        Page::Settings => settings::page(app),
        Page::Notes => settings::notes_page(app),
        Page::NewShortcut => edit::new_shortcut_page(app),
    };
    widget::container(widget::scrollable(page))
        .padding([8, 0])
        .into()
}

/// The shortcut's sheet: the popup's card by the panel, over a faint shade that closes it when
/// clicked.
pub fn overlay(app: &App) -> El<'_> {
    use cosmic::applet::cosmic_panel_config::PanelAnchor;
    let card = widget::container(popup(app))
        .width(Length::Fixed(POPUP_WIDTH))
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

/// One key as a key cap.
#[derive(Clone, Copy)]
enum Look {
    Plain,
    /// A removed key.
    Faded,
    /// A key the search matched.
    Lit,
}

fn cap(label: String, look: Look) -> El<'static> {
    widget::container(text::caption(label))
        .padding([1, 6])
        .style(move |theme: &cosmic::Theme| {
            let cosmic = theme.cosmic();
            let mut color: Color = cosmic.on_bg_component_color().into();
            let mut edge: Color = cosmic.bg_component_divider().into();
            match look {
                Look::Plain => {}
                Look::Faded => color.a = 0.5,
                Look::Lit => {
                    color = cosmic.accent_text_color().into();
                    edge = cosmic.accent_color().into();
                }
            }
            widget::container::Style {
                text_color: Some(color),
                background: Some(Background::Color(cosmic.bg_component_color().into())),
                border: Border {
                    radius: cosmic.corner_radii.radius_s.into(),
                    width: 1.0,
                    color: edge,
                },
                ..widget::container::Style::default()
            }
        })
        .into()
}

fn cap_row(parts: Vec<El<'static>>) -> El<'static> {
    Row::with_children(parts)
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

/// Key caps for keys, a step after another for a sequence.
fn caps(keys: &Keys) -> El<'static> {
    lit_caps(keys, &[])
}

/// Key caps for keys, with those `lit` says the search matched in the accent colour.
fn lit_caps(keys: &Keys, lit: &[bool]) -> El<'static> {
    let mut lit = lit.iter().copied();
    let mut parts: Vec<El<'static>> = Vec::new();
    for (index, step) in keys.steps.iter().enumerate() {
        if index > 0 {
            parts.push(text::caption("then").into());
        }
        for key in step {
            let look = if keys.disabled {
                Look::Faded
            } else if lit.next().unwrap_or(false) {
                Look::Lit
            } else {
                Look::Plain
            };
            parts.push(cap(key.clone(), look));
        }
    }
    cap_row(parts)
}

fn binding_caps(binding: &Binding) -> El<'static> {
    cap_row(
        names::key_labels(binding)
            .into_iter()
            .map(|key| cap(key, Look::Plain))
            .collect(),
    )
}

/// Keys as they are written, such as `Super+Shift+T`.
fn keys_text(binding: &Binding) -> String {
    names::key_labels(binding).join("+")
}

/// The field for the keys, with what is wrong with them, or what they do already.
fn draft_rows(draft: &Draft) -> Vec<El<'static>> {
    if let Some(conflict) = &draft.conflict {
        return vec![
            padded_control(row(vec![
                tinted_icon("dialog-warning-symbolic", Some(Tint::Warning)),
                text::caption(format!(
                    "{} is used by {}.",
                    keys_text(&conflict.binding),
                    conflict.name
                ))
                .width(Length::Fill)
                .into(),
                widget::button::standard("Cancel")
                    .on_press(Message::CancelDraft)
                    .into(),
                widget::button::destructive("Replace")
                    .on_press(Message::Replace)
                    .into(),
            ]))
            .into(),
        ];
    }
    let typed = !draft.typed.trim().is_empty();
    let field = widget::text_input("Such as Super+Shift+T", draft.typed.clone())
        .id(draft_id())
        .on_input(Message::DraftInput)
        .on_submit(|_| Message::SubmitDraft)
        .width(Length::Fill);
    let mut rows = vec![
        padded_control(row(vec![
            field.into(),
            widget::button::standard("Cancel")
                .on_press(Message::CancelDraft)
                .into(),
            widget::button::suggested("Set")
                .on_press_maybe(typed.then_some(Message::SubmitDraft))
                .into(),
        ]))
        .into(),
    ];
    if let Some(problem) = &draft.problem {
        rows.push(
            padded_control(row(vec![
                tinted_icon("dialog-warning-symbolic", Some(Tint::Warning)),
                text::caption(problem.clone()).width(Length::Fill).into(),
            ]))
            .into(),
        );
    }
    rows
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

/// A symbolic icon of the theme, painted in `tint`.
fn tinted_icon(name: &str, tint: Option<Tint>) -> El<'static> {
    let symbol = icon::from_name(name.to_owned()).size(ICON).icon();
    match tint {
        Some(tint) => symbol.class(icons::tinted(tint)).into(),
        None => symbol.into(),
    }
}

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

/// The title of a page, with a button back to `back`.
fn heading_row(title: &str, back: Page) -> El<'_> {
    padded_control(row(vec![
        widget::button::icon(icon::from_name("go-previous-symbolic"))
            .on_press(Message::Page(back))
            .into(),
        text::heading(title).width(Length::Fill).into(),
    ]))
    .into()
}

fn caption_line(message: impl Into<String>) -> El<'static> {
    padded_control(text::caption(message.into()).width(Length::Fill)).into()
}

fn section_heading(title: impl Into<String>) -> El<'static> {
    padded_control(text::caption_heading(title.into()).width(Length::Fill)).into()
}

fn indented<'a>(content: impl Into<El<'a>>) -> El<'a> {
    row(vec![
        space::horizontal().width(INDENT).into(),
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

fn toggle_line(label: impl Into<String>, on: bool, message: OnToggle<'_>) -> El<'_> {
    padded_control(row(vec![
        text::body(label.into()).width(Length::Fill).into(),
        toggler(on).on_toggle(message).into(),
    ]))
    .into()
}

/// A text field under its label, kept as it is typed.
fn field<'a>(
    label: &'a str,
    placeholder: &'a str,
    value: &'a str,
    on_input: fn(String) -> Message,
) -> El<'a> {
    padded_control(
        widget::Column::with_children(vec![
            text::body(label).into(),
            widget::text_input(placeholder, value)
                .on_input(on_input)
                .width(Length::Fill)
                .into(),
        ])
        .spacing(4),
    )
    .into()
}
