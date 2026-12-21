//! The applet's own settings, the user's notes, and the rows about a new version.

use std::collections::BTreeSet;

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, space, text};
use cosmic_applet_update::InstallKind;
use cosmic_cheatsheet_core::{Category, Note, Source};

use super::{
    El, caps, caption_line, column, field, heading_row, line, row, section_heading, tinted_icon,
    toggle_line, two_lines,
};
use crate::app::{APPLET, App, Message, PROJECT_URL, Page};

pub(super) fn page(app: &App) -> El<'_> {
    let config = &app.config;
    let mut items = vec![
        heading_row("Settings", Page::Main),
        toggle_line(
            "Show removed keys",
            config.show_disabled,
            Box::new(Message::SetShowDisabled),
        ),
        line(),
        section_heading("Sections"),
    ];
    let apps: BTreeSet<&str> = config.notes.iter().map(|note| note.app.as_str()).collect();
    let sections = Category::SHORTCUTS
        .into_iter()
        .chain(apps.into_iter().map(|app| Category::Note(app.to_owned())));
    items.extend(sections.map(|category| {
        let key = category.key();
        toggle_line(
            category.title().to_owned(),
            !config.is_hidden(&key),
            Box::new(move |shown| Message::SetCategoryShown(key.clone(), shown)),
        )
    }));
    items.push(caption_line("A search looks in hidden sections too."));
    items.push(line());
    items.push(
        menu_button(row(vec![
            two_lines(
                "Notes".to_owned(),
                "Shortcuts of your apps, to look up here".to_owned(),
            ),
            tinted_icon("go-next-symbolic", None),
        ]))
        .on_press(Message::Page(Page::Notes))
        .into(),
    );
    items.push(line());
    items.push(toggle_line(
        "Look for updates",
        config.check_updates,
        Box::new(Message::SetCheckUpdates),
    ));
    items.push(
        menu_button(row(vec![
            text::caption(format!("Cheat sheet applet {}", APPLET.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

/// The user's notes, each to edit in place, and one more to add.
pub(super) fn notes_page(app: &App) -> El<'_> {
    let notes = &app.config.notes;
    let mut items = vec![
        heading_row("Notes", Page::Settings),
        caption_line(
            "Keys as you would type them: Ctrl+Shift+T. Commas between alternatives, spaces \
             between steps.",
        ),
    ];
    let editing = app.note_draft.as_ref();
    for (index, note) in notes.iter().enumerate() {
        match editing.filter(|(at, _)| *at == index) {
            Some((_, draft)) => items.extend(editor(index, draft, true)),
            None => items.push(note_row(app, index, note)),
        }
    }
    match editing.filter(|(at, _)| *at >= notes.len()) {
        Some((index, draft)) => items.extend(editor(*index, draft, false)),
        None => items.push(
            padded_control(row(vec![
                widget::button::standard("Add a note")
                    .on_press(Message::EditNote(notes.len()))
                    .into(),
            ]))
            .into(),
        ),
    }
    column(items)
}

fn note_row<'a>(app: &'a App, index: usize, note: &'a Note) -> El<'a> {
    let mut parts = vec![two_lines(note.title.clone(), note.app.clone())];
    if let Some(keys) = app
        .entry(&Source::Note(index))
        .and_then(|entry| entry.keys.first())
    {
        parts.push(caps(keys));
    }
    menu_button(row(parts))
        .on_press(Message::EditNote(index))
        .into()
}

fn editor(index: usize, note: &Note, saved: bool) -> Vec<El<'_>> {
    let ready = !note.app.trim().is_empty() && !note.title.trim().is_empty();
    let mut buttons: Vec<El<'_>> = Vec::new();
    if saved {
        buttons.push(
            widget::button::destructive("Delete")
                .on_press(Message::DeleteNote(index))
                .into(),
        );
    }
    buttons.push(space::horizontal().width(Length::Fill).into());
    buttons.push(
        widget::button::standard("Cancel")
            .on_press(Message::CancelNote)
            .into(),
    );
    buttons.push(
        widget::button::suggested("Save")
            .on_press_maybe(ready.then_some(Message::SaveNote))
            .into(),
    );
    vec![
        field("App", "e.g. Firefox", &note.app, Message::SetNoteApp),
        field(
            "What it does",
            "e.g. Reopen a closed tab",
            &note.title,
            Message::SetNoteTitle,
        ),
        field(
            "Keys",
            "e.g. Ctrl+Shift+T",
            &note.keys,
            Message::SetNoteKeys,
        ),
        padded_control(row(buttons)).into(),
        line(),
    ]
}

fn with_button(title: String, button: El<'_>) -> El<'_> {
    padded_control(row(vec![
        text::body(title).width(Length::Fill).into(),
        button,
    ]))
    .into()
}

pub(super) fn update_rows(app: &App) -> Vec<El<'_>> {
    let update = &app.upgrade;
    if let Some(version) = app.restart_pending() {
        return vec![with_button(
            format!("Version {version} is installed."),
            widget::button::suggested("Restart")
                .on_press(Message::Restart)
                .into(),
        )];
    }
    let Some(release) = &update.available else {
        return Vec::new();
    };
    let title = format!("Version {} is available", release.version);
    let mut rows = match &update.kind {
        InstallKind::Script { .. } => {
            let label = if update.installing {
                "Updating…"
            } else {
                "Update"
            };
            vec![with_button(
                title,
                widget::button::suggested(label)
                    .on_press_maybe((!update.installing).then_some(Message::InstallUpdate))
                    .into(),
            )]
        }
        InstallKind::Repository { command } => vec![
            caption_line(title),
            caption_line(format!("Your package manager brings it: {command}")),
        ],
        InstallKind::Other => vec![with_button(
            title,
            widget::button::standard("Release notes")
                .on_press(Message::OpenUrl(release.url.clone()))
                .into(),
        )],
    };
    if let Some(error) = &update.error {
        rows.push(caption_line(format!("The update failed: {error}")));
    }
    rows
}
