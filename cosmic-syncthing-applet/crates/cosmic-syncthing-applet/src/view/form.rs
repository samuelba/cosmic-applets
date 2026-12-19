//! The form that adds or changes a server.

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::widget::{self, text};

use super::{El, caption_line, column, heading_row, row};
use crate::app::{App, Message, Page, first_input};
use crate::forms::{Field, Typed};

pub(super) fn page(app: &App) -> El<'_> {
    let Some(form) = &app.form else {
        return column(vec![heading_row("Server", Some(Page::Settings), None)]);
    };
    let title = if form.editing.is_some() {
        "Change server"
    } else {
        "Add a server"
    };
    let mut items = vec![heading_row(title, Some(Page::Settings), None)];
    items.push(labelled(
        "Name",
        widget::text_input("My NAS", &form.name)
            .id(first_input())
            .on_input(|name| Message::FormInput(Field::Name, Typed(name)))
            .on_submit(|_| Message::FormSubmit)
            .into(),
    ));
    if form.is_local() {
        items.push(caption_line(
            "This computer's Syncthing is reached through its own config, with its own key.",
        ));
    } else {
        items.push(labelled(
            "Address",
            widget::text_input("https://nas.lan:8384", &form.url)
                .on_input(|url| Message::FormInput(Field::Url, Typed(url)))
                .on_submit(|_| Message::FormSubmit)
                .into(),
        ));
        let has_key = form.editing.is_some();
        let placeholder = if has_key {
            "Keep the key it has"
        } else {
            "From Settings › General in the Web UI"
        };
        items.push(labelled(
            "API key",
            widget::secure_input(
                placeholder,
                &form.key.0,
                Some(Message::FormShowKey),
                !form.key_shown,
            )
            .on_input(|key| Message::FormInput(Field::Key, Typed(key)))
            .on_submit(|_| Message::FormSubmit)
            .into(),
        ));
        if let Some(pin) = &form.pin {
            items.push(caption_line(format!("Trusted certificate: {pin}")));
        }
    }
    if let Some(error) = &form.error {
        items.push(caption_line(error.clone()));
    }
    if let Some(offered) = &form.offered {
        items.push(caption_line("Its certificate's SHA-256 fingerprint is"));
        items.push(caption_line(wrapped(offered)));
        items.push(caption_line(
            "Trust it only if it is the fingerprint of https-cert.pem in the server's Syncthing \
             folder.",
        ));
    }
    items.push(buttons(app));
    column(items)
}

fn labelled<'a>(label: &'a str, input: El<'a>) -> El<'a> {
    padded_control(widget::Column::with_children([text::caption(label).into(), input]).spacing(4))
        .into()
}

fn buttons(app: &App) -> El<'_> {
    let Some(form) = &app.form else {
        return column(Vec::new());
    };
    let mut parts: Vec<El<'_>> = Vec::new();
    if form.editing.is_some() {
        parts.push(
            widget::button::destructive("Remove")
                .on_press_maybe((!form.checking).then_some(Message::FormRemove))
                .into(),
        );
    }
    parts.push(widget::Space::new().width(Length::Fill).into());
    parts.push(
        widget::button::standard("Cancel")
            .on_press(Message::FormCancel)
            .into(),
    );
    if form.offered.is_some() {
        parts.push(
            widget::button::suggested("Trust")
                .on_press_maybe((!form.checking).then_some(Message::FormTrust))
                .into(),
        );
        return padded_control(row(parts)).into();
    }
    if form.can_save_anyway {
        parts.push(
            widget::button::standard("Save anyway")
                .on_press(Message::FormSaveAnyway)
                .into(),
        );
    }
    let label = if form.checking { "Checking…" } else { "Save" };
    parts.push(
        widget::button::suggested(label)
            .on_press_maybe((!form.checking).then_some(Message::FormSubmit))
            .into(),
    );
    padded_control(row(parts)).into()
}

/// A fingerprint in lines of 16 bytes, so that it fits the popup.
fn wrapped(fingerprint: &str) -> String {
    let bytes: Vec<&str> = fingerprint.split(':').collect();
    bytes
        .chunks(16)
        .map(|line| line.join(":"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_fingerprints_are_wrapped() {
        let fingerprint = vec!["AB"; 32].join(":");
        let lines: Vec<String> = super::wrapped(&fingerprint)
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 47);
        assert_eq!(super::wrapped("AB:CD"), "AB:CD");
    }
}
