//! The popup's first page: the menu, or a submenu, or what was found by typing.

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::widget::{self, icon, space, text, toggler};
use cosmic_command_core::{Icon, Item, Kind, Open};

use super::{
    El, ICON, caption_line, column, dismissable, heading_row, icon_button, indented, line,
    menu_row, named_icon, note, row, section_heading, settings, tinted, tinted_icon, two_lines,
};
use crate::app::{App, Message, Page};

pub(super) fn page(app: &App) -> El<'_> {
    let mut items = Vec::new();
    if let Some(submenu) = app.submenu() {
        items.push(heading_row(app.label(submenu).to_owned(), true, None));
    }
    items.extend(settings::update_rows(app));
    items.extend(problem_rows(app));
    if app.query.is_empty() {
        let level = app.level();
        if level.iter().all(|item| item.hidden) {
            items.push(caption_line(if app.submenu().is_some() {
                "This submenu is empty."
            } else {
                "The menu is empty. Edit it to add commands, folders and pages."
            }));
        }
        let mut separated = app.submenu().is_some();
        for item in level {
            items.extend(item_rows(app, item, None, 0, &mut separated));
        }
    } else {
        items.push(search_row(app));
        let hits = app.rows();
        if hits.is_empty() {
            items.push(caption_line("Nothing matches."));
        }
        let mut separated = true;
        for hit in hits {
            if let Some(item) = app.menu.find(&hit.id) {
                items.extend(item_rows(app, item, hit.trail, 0, &mut separated));
            }
        }
    }
    items.extend(footer());
    column(items)
}

/// What is wrong with the menu's file.
fn problem_rows(app: &App) -> Vec<El<'_>> {
    let mut rows = Vec::new();
    if let Some(error) = &app.menu_error {
        rows.push(
            padded_control(row(vec![
                tinted_icon(
                    "dialog-error-symbolic",
                    Some(cosmic_command_core::Tint::Destructive),
                ),
                widget::Column::with_children(vec![
                    text::body("The menu's file has a mistake").into(),
                    text::caption(error.clone()).into(),
                ])
                .width(Length::Fill)
                .into(),
                widget::button::text("Open")
                    .on_press(Message::OpenMenuFile)
                    .into(),
            ]))
            .into(),
        );
    }
    if !app.warnings.is_empty() && !app.warnings_dismissed {
        let text = if app.warnings.len() == 1 {
            app.warnings[0].clone()
        } else {
            format!(
                "{} and {} more in the menu's file.",
                app.warnings[0],
                app.warnings.len() - 1
            )
        };
        rows.push(dismissable(
            "dialog-warning-symbolic",
            text,
            Message::DismissWarnings,
        ));
    }
    rows
}

fn search_row(app: &App) -> El<'_> {
    padded_control(row(vec![
        named_icon("system-search-symbolic"),
        text::body(app.query.clone()).width(Length::Fill).into(),
        text::caption("Esc clears").into(),
    ]))
    .into()
}

/// The icon an item shows: its own, or one for what it does.
fn item_icon(item: &Item) -> El<'static> {
    match &item.icon {
        Some(Icon::File(_)) => match item.icon.as_ref().and_then(Icon::path) {
            Some(path) => widget::icon(icon::from_path(path)).size(ICON).into(),
            None => space::horizontal().width(f32::from(ICON)).into(),
        },
        Some(Icon::Name(name)) => {
            let symbol = icon::from_name(name.clone()).size(ICON).icon();
            match item.tint {
                Some(tint) => symbol.class(tinted(tint)).into(),
                None => symbol.into(),
            }
        }
        None => {
            let name = match &item.kind {
                Kind::Command(_) => "system-run-symbolic",
                Kind::Open(Open::Url(_)) => "web-browser-symbolic",
                Kind::Open(Open::Path(_)) => "folder-symbolic",
                Kind::Open(Open::App(_)) => "application-x-executable-symbolic",
                Kind::Open(Open::Copy(_)) => "edit-copy-symbolic",
                Kind::Toggle(_) => "emblem-system-symbolic",
                Kind::Submenu { .. } => "view-list-symbolic",
                Kind::Separator => return space::horizontal().width(f32::from(ICON)).into(),
            };
            tinted_icon(name, item.tint)
        }
    }
}

/// What stands at the end of an item's row: a switch, a way into a submenu, or what is going on.
fn trailing(app: &App, item: &Item) -> Vec<El<'static>> {
    let running = app.running.contains_key(&item.id);
    let mut parts = Vec::new();
    if running {
        parts.push(widget::indeterminate_circular().size(16.0).into());
    }
    match &item.kind {
        Kind::Toggle(_) => {
            let id = item.id.clone();
            parts.push(
                toggler(app.toggle_state(&item.id))
                    .on_toggle_maybe(
                        (!running).then_some(move |on| Message::Switch(id.clone(), on)),
                    )
                    .into(),
            );
        }
        Kind::Submenu { inline, .. } => {
            let name = match (
                *inline && app.query.is_empty(),
                app.unfolded.contains(&item.id),
            ) {
                (true, true) => "go-down-symbolic",
                _ => "go-next-symbolic",
            };
            parts.push(named_icon(name));
        }
        Kind::Command(_) if running => parts.push(icon_button(
            "process-stop-symbolic",
            "Stop it",
            Some(Message::Cancel(item.id.clone())),
        )),
        Kind::Command(command) if command.terminal => {
            parts.push(tinted_icon("utilities-terminal-symbolic", None));
        }
        _ => {}
    }
    parts
}

/// An item's rows: the item, what came of it, the question before it runs, and the items of an
/// unfolded inline submenu.
fn item_rows<'a>(
    app: &'a App,
    item: &'a Item,
    trail: Option<String>,
    depth: usize,
    separated: &mut bool,
) -> Vec<El<'a>> {
    if item.hidden {
        return Vec::new();
    }
    if item.is_separator() {
        let mut rows = Vec::new();
        // Two lines in a row, or one at the top, are one too many.
        if !*separated {
            rows.push(line());
        }
        if !item.label.is_empty() {
            rows.push(indented(section_heading(item.label.clone()), depth));
        }
        *separated = true;
        return rows;
    }
    *separated = false;
    let label = app.label(item).to_owned();
    let words: El<'a> = match trail.filter(|trail| !trail.is_empty()) {
        Some(trail) => two_lines(label, trail),
        None => text::body(label).width(Length::Fill).into(),
    };
    let words: El<'a> = match &item.tooltip {
        Some(tooltip) => widget::tooltip(
            words,
            text::caption(tooltip.clone()),
            widget::tooltip::Position::Bottom,
        )
        .into(),
        None => words,
    };
    let mut parts = vec![item_icon(item), words];
    parts.extend(trailing(app, item));
    let mut rows = vec![indented(
        menu_row(
            row(parts),
            Message::Activate(item.id.clone()),
            app.is_highlighted(&item.id),
        ),
        depth,
    )];
    rows.extend(note(app, &item.id).map(|note| indented(note, depth)));
    if app.ask.as_deref() == Some(&item.id) {
        rows.push(indented(ask_row(item), depth));
    }
    if let Kind::Submenu {
        items,
        inline: true,
    } = &item.kind
        && app.query.is_empty()
        && app.unfolded.contains(&item.id)
    {
        let mut inner = true;
        for child in items {
            rows.extend(item_rows(app, child, None, depth + 1, &mut inner));
        }
    }
    rows
}

fn ask_row(item: &Item) -> El<'static> {
    padded_control(row(vec![
        text::caption(format!("Run “{}”?", item.label))
            .width(Length::Fill)
            .into(),
        widget::button::standard("Cancel")
            .on_press(Message::CancelAsk)
            .into(),
        widget::button::suggested("Run")
            .on_press(Message::Confirm)
            .into(),
    ]))
    .into()
}

fn footer() -> Vec<El<'static>> {
    vec![
        line(),
        padded_control(row(vec![
            icon_button(
                "document-open-recent-symbolic",
                "Run history",
                Some(Message::Page(Page::History)),
            ),
            icon_button(
                "document-edit-symbolic",
                "Edit the menu",
                Some(Message::EditMenu),
            ),
            icon_button(
                "text-x-generic-symbolic",
                "Open the menu's file",
                Some(Message::OpenMenuFile),
            ),
            space::horizontal().width(Length::Fill).into(),
            icon_button(
                "emblem-system-symbolic",
                "Settings",
                Some(Message::Page(Page::Settings)),
            ),
        ]))
        .into(),
    ]
}
