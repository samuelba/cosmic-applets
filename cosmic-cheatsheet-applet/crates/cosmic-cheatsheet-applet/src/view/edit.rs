//! An unfolded entry, with its bindings to change, and the page for a new custom command.

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::widget::{self, space, text};
use cosmic_cheatsheet_core::{Action, Binding, Entry, Keys, Source};

use super::{
    El, binding_caps, caps, caption_line, column, draft_rows, field, heading_row, icon_button,
    indented, keys_text, row, tinted_icon,
};
use crate::app::{App, Message, NewCommand, Page, Target};
use crate::icons::Tint;

/// The rows under an unfolded entry.
pub(super) fn rows<'a>(app: &'a App, entry: &'a Entry) -> Vec<El<'a>> {
    match &entry.source {
        Source::Shortcut(action) => shortcut_rows(app, entry, action),
        Source::Note(_) => {
            let mut rows: Vec<El<'a>> = entry
                .keys
                .iter()
                .skip(1)
                .map(|keys| indented(padded_control(caps(keys))))
                .collect();
            rows.push(indented(padded_control(row(vec![
                text::caption("Your note").width(Length::Fill).into(),
                widget::button::standard("Edit notes")
                    .on_press(Message::Page(Page::Notes))
                    .into(),
            ]))));
            rows
        }
    }
}

fn editing<'a>(
    app: &'a App,
    action: &Action,
    old: Option<&Binding>,
) -> Option<&'a crate::app::Draft> {
    app.draft.as_ref().filter(|draft| match &draft.target {
        Target::Binding { action: a, old: o } => a == action && o.as_ref() == old,
        Target::Command => false,
    })
}

fn shortcut_rows<'a>(app: &'a App, entry: &'a Entry, action: &'a Action) -> Vec<El<'a>> {
    let mut rows = Vec::new();
    if let Some(command) = &entry.command {
        rows.push(indented(caption_line(command.clone())));
    }
    for keys in &entry.keys {
        let Some(binding) = &keys.binding else {
            continue;
        };
        match editing(app, action, Some(binding)) {
            Some(draft) => rows.extend(draft_rows(draft).into_iter().map(indented)),
            None => rows.push(indented(binding_row(action, keys, binding))),
        }
    }
    if let Some(draft) = editing(app, action, None) {
        rows.extend(draft_rows(draft).into_iter().map(indented));
    }
    let mut buttons: Vec<El<'a>> = vec![
        widget::button::standard("Add keys")
            .on_press(Message::Edit(action.clone(), None))
            .into(),
        space::horizontal().width(Length::Fill).into(),
    ];
    if entry.modified && entry.has_defaults() {
        buttons.push(
            widget::button::standard("Reset")
                .on_press(Message::Reset(action.clone()))
                .into(),
        );
    }
    if entry.is_custom_command() {
        buttons.push(
            widget::button::destructive("Delete")
                .on_press(Message::Delete(action.clone()))
                .into(),
        );
    }
    rows.push(indented(padded_control(row(buttons))));
    rows
}

/// A binding with buttons to change and remove it, or a removed default to bind again.
fn binding_row(action: &Action, keys: &Keys, binding: &Binding) -> El<'static> {
    let mut parts = vec![caps(keys)];
    if keys.disabled {
        parts.push(text::caption("Removed").width(Length::Fill).into());
        parts.push(icon_button(
            "edit-undo-symbolic",
            "Bind again",
            Some(Message::Restore(action.clone(), binding.clone())),
        ));
    } else {
        if !keys.is_default {
            parts.push(text::caption("Yours").into());
        }
        parts.push(space::horizontal().width(Length::Fill).into());
        parts.push(icon_button(
            "edit-symbolic",
            "Change the keys",
            Some(Message::Edit(action.clone(), Some(binding.clone()))),
        ));
        parts.push(icon_button(
            "list-remove-symbolic",
            "Remove the keys",
            Some(Message::Remove(binding.clone())),
        ));
    }
    padded_control(row(parts)).into()
}

/// A command of the user's own: its name, what it runs, and its keys.
pub(super) fn new_shortcut_page(app: &App) -> El<'_> {
    let NewCommand {
        name,
        command,
        keys,
    } = &app.new_command;
    let mut items = vec![
        heading_row("New shortcut", Page::Main),
        field("Name", "Open the notes", name, Message::SetNewName),
        field(
            "Command",
            "e.g. gnome-text-editor",
            command,
            Message::SetNewCommand,
        ),
    ];
    if let Some(draft) = app.draft.as_ref().filter(|d| d.target == Target::Command) {
        items.extend(draft_rows(draft));
    } else {
        let shown: El<'_> = match keys {
            Some(keys) => binding_caps(keys),
            None => text::caption("No keys yet").into(),
        };
        items.push(
            padded_control(row(vec![
                text::body("Keys").into(),
                shown,
                space::horizontal().width(Length::Fill).into(),
                widget::button::standard(if keys.is_some() { "Change" } else { "Set keys" })
                    .on_press(Message::EnterNewKeys)
                    .into(),
            ]))
            .into(),
        );
    }
    if let Some(keys) = keys
        && let Some(used) = app.bound_to(keys)
    {
        items.push(
            padded_control(row(vec![
                tinted_icon("dialog-warning-symbolic", Some(Tint::Warning)),
                text::caption(format!(
                    "{} is used by {used}. Adding takes the keys from it.",
                    keys_text(keys)
                ))
                .width(Length::Fill)
                .into(),
            ]))
            .into(),
        );
    }
    let ready = keys.is_some() && !command.trim().is_empty();
    items.push(
        padded_control(row(vec![
            space::horizontal().width(Length::Fill).into(),
            widget::button::standard("Cancel")
                .on_press(Message::Page(Page::Main))
                .into(),
            widget::button::suggested("Add")
                .on_press_maybe(ready.then_some(Message::SaveNewCommand))
                .into(),
        ]))
        .into(),
    );
    column(items)
}
