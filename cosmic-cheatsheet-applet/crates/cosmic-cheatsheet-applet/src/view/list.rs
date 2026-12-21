//! The popup's first page: the search, and the shortcuts by section or as found.

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::iced::widget::{rich_text, span};
use cosmic::widget::{self, text};
use cosmic_cheatsheet_core::search::{Highlighter, Query};
use cosmic_cheatsheet_core::{Category, Entry};

use super::{
    El, caption_line, column, dismissable, edit, icon_button, keys_text, line, lit_caps, menu_row,
    row, search_id, section_heading, settings, tinted_icon,
};
use crate::app::{App, Message, Page};
use crate::icons::{self, Tint};

pub(super) fn page(app: &App) -> El<'_> {
    let mut items = settings::update_rows(app);
    if let Some(problem) = &app.problem {
        items.push(dismissable(
            "dialog-error-symbolic",
            format!("The shortcuts cannot be saved: {problem}"),
            Message::DismissProblem,
        ));
    }
    items.extend(search_rows(app));
    let visible = app.visible();
    let searching = !app.query.trim().is_empty();
    let free = matches!(app.search_query(), Query::Keys(binding) if is_free(app, &binding));
    if searching && visible.is_empty() && !free {
        items.push(caption_line("Nothing matches."));
    }
    let custom_shown = !searching && !app.config.is_hidden(&Category::Custom.key());
    let mut section: Option<&Category> = None;
    let mut new_shortcut_done = !custom_shown;
    let mut highlighter = Highlighter::new(&app.query);
    for (place, &index) in visible.iter().enumerate() {
        let entry = &app.entries[index];
        if !searching && section != Some(&entry.category) {
            if !new_shortcut_done && entry.category > Category::Custom {
                if section != Some(&Category::Custom) {
                    items.push(section_heading(Category::Custom.title()));
                }
                items.push(new_shortcut_row());
                new_shortcut_done = true;
            }
            section = Some(&entry.category);
            items.push(section_heading(entry.category.title()));
        }
        items.push(entry_row(
            entry,
            &mut highlighter,
            Some(place) == app.highlight,
        ));
        if app.unfolded.as_ref() == Some(&entry.source) {
            items.extend(edit::rows(app, entry));
        }
    }
    if !new_shortcut_done {
        if section != Some(&Category::Custom) {
            items.push(section_heading(Category::Custom.title()));
        }
        items.push(new_shortcut_row());
    }
    items.extend(footer());
    column(items)
}

/// The search field, with whether keys typed into it are free.
fn search_rows(app: &App) -> Vec<El<'_>> {
    let mut field = widget::search_input("Search, or type keys such as Super+T", &app.query)
        .id(search_id())
        .on_submit(|_| Message::Submit)
        .on_input(Message::Search)
        .on_tab(Message::Next)
        .width(Length::Fill);
    if !app.query.is_empty() {
        field = field.on_clear(Message::Search(String::new()));
    }
    let mut rows = vec![padded_control(field).into()];
    if let Query::Keys(binding) = app.search_query()
        && is_free(app, &binding)
    {
        rows.push(
            padded_control(row(vec![
                tinted_icon("object-select-symbolic", Some(Tint::Success)),
                text::caption(format!("{} is free.", keys_text(&binding)))
                    .width(Length::Fill)
                    .into(),
            ]))
            .into(),
        );
    }
    rows
}

fn is_free(app: &App, binding: &cosmic_cheatsheet_core::Binding) -> bool {
    binding.key.is_some() && app.bound_to(binding).is_none()
}

/// An entry: its name, a dot when it differs from COSMIC's, and the keys the search matched best,
/// or its first, with what the search matched in the accent colour.
fn entry_row<'a>(entry: &'a Entry, highlighter: &mut Highlighter, highlighted: bool) -> El<'a> {
    let mut parts: Vec<El<'a>> = vec![name(entry, &highlighter.name(entry))];
    if entry.modified {
        parts.push(
            widget::tooltip(
                widget::icon(icons::modified())
                    .size(8)
                    .class(icons::tinted(Tint::Accent)),
                text::caption("Changed from COSMIC's"),
                widget::tooltip::Position::Bottom,
            )
            .into(),
        );
    }
    match highlighter.keys(entry) {
        Some((keys, lit)) => parts.push(lit_caps(keys, &lit)),
        None => parts.push(text::caption("No keys").into()),
    }
    let more = entry.active_keys().count().saturating_sub(1);
    if more > 0 {
        parts.push(text::caption(format!("+{more}")).into());
    }
    menu_row(
        row(parts),
        Message::Unfold(entry.source.clone()),
        highlighted,
    )
}

fn name<'a>(entry: &'a Entry, lit: &[usize]) -> El<'a> {
    if lit.is_empty() {
        return text::body(entry.name.as_str()).width(Length::Fill).into();
    }
    let accent: cosmic::iced::Color = cosmic::theme::active().cosmic().accent_text_color().into();
    let mut spans = Vec::new();
    let mut piece = String::new();
    let mut piece_lit = false;
    for (at, letter) in entry.name.chars().enumerate() {
        let letter_lit = lit.binary_search(&at).is_ok();
        if letter_lit != piece_lit && !piece.is_empty() {
            spans.push(name_span(std::mem::take(&mut piece), piece_lit, accent));
        }
        piece_lit = letter_lit;
        piece.push(letter);
    }
    spans.push(name_span(piece, piece_lit, accent));
    rich_text(spans)
        .size(14)
        .line_height(cosmic::iced::widget::text::LineHeight::Absolute(
            21.0.into(),
        ))
        .font(cosmic::font::default())
        .width(Length::Fill)
        .into()
}

fn name_span(
    piece: String,
    lit: bool,
    accent: cosmic::iced::Color,
) -> cosmic::iced::widget::text::Span<'static, (), cosmic::font::Font> {
    let piece = span(piece);
    if lit {
        piece.color(accent).font(cosmic::font::bold())
    } else {
        piece
    }
}

fn new_shortcut_row() -> El<'static> {
    menu_row(
        row(vec![
            tinted_icon("list-add-symbolic", None),
            text::body("New shortcut…").width(Length::Fill).into(),
        ]),
        Message::Page(Page::NewShortcut),
        false,
    )
}

fn footer() -> Vec<El<'static>> {
    vec![
        line(),
        padded_control(row(vec![
            text::caption("↑↓ move · Enter opens · Esc goes back")
                .width(Length::Fill)
                .into(),
            icon_button(
                "emblem-system-symbolic",
                "Settings",
                Some(Message::Page(Page::Settings)),
            ),
        ]))
        .into(),
    ]
}
