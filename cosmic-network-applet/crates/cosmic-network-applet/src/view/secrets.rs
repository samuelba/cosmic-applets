//! Where passwords are typed: for a new Wi-Fi network, and when NetworkManager asks.

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::widget::{self, space, text, text_input, toggler};

use super::{El, indented, named_icon, row};
use crate::app::{Message, first_input};
use crate::forms::{JoinField, JoinForm, PromptForm, Typed};

struct Input<'a> {
    label: String,
    value: &'a str,
    hidden: bool,
    /// Shows or hides what is typed, for a hidden field.
    show: Message,
    shown: bool,
    first: bool,
}

fn input<'a>(
    input: Input<'a>,
    change: impl Fn(Typed) -> Message + 'a,
    submit: Option<Message>,
) -> El<'a> {
    let mut field = if input.hidden {
        text_input::secure_input(input.label, input.value, Some(input.show), !input.shown)
    } else {
        text_input::text_input(input.label, input.value)
    };
    if input.first {
        field = field.id(first_input());
    }
    field
        .on_input(move |value| change(Typed(value)))
        .on_submit_maybe(submit.map(|submit| move |_| submit.clone()))
        .width(Length::Fill)
        .into()
}

fn buttons(cancel: Message, label: &'static str, submit: Option<Message>) -> El<'static> {
    row(vec![
        space::horizontal().width(Length::Fill).into(),
        widget::button::standard("Cancel").on_press(cancel).into(),
        widget::button::suggested(label)
            .on_press_maybe(submit)
            .into(),
    ])
    .into()
}

fn warning(message: String) -> El<'static> {
    row(vec![
        named_icon("dialog-warning-symbolic"),
        text::caption(message).width(Length::Fill).into(),
    ])
    .into()
}

fn form(parts: Vec<El<'_>>) -> El<'_> {
    padded_control(widget::Column::with_children(parts).spacing(8)).into()
}

/// A question from NetworkManager.
pub(super) fn prompt(asked: &PromptForm) -> El<'_> {
    let prompt = &asked.prompt;
    let submit = asked.ready().map(|_| Message::PromptSubmit);
    let mut parts: Vec<El<'_>> = vec![text::heading(prompt.name.as_str()).into()];
    if let Some(message) = &prompt.wanted.message {
        parts.push(text::caption(message.as_str()).into());
    }
    if prompt.rejected {
        parts.push(warning("That was not accepted. Try again.".to_owned()));
    }
    for (index, field) in prompt.wanted.fields.iter().enumerate() {
        let key = field.key.clone();
        parts.push(input(
            Input {
                label: field.label.clone(),
                value: asked.value(&field.key),
                hidden: field.hidden,
                show: Message::PromptShow,
                shown: asked.shown,
                first: index == 0,
            },
            move |value| Message::PromptInput(key.clone(), value),
            submit.clone(),
        ));
    }
    parts.push(buttons(Message::PromptCancel, "Connect", submit));
    form(parts)
}

/// The login for a network without a profile.
pub(super) fn join(login: &JoinForm) -> El<'_> {
    let submit = login.ready().map(|_| Message::JoinSubmit);
    let enterprise = login.is_enterprise();
    let field = |label: &str, value, hidden, first| Input {
        label: label.to_owned(),
        value,
        hidden,
        show: Message::JoinShow,
        shown: login.shown,
        first,
    };
    let mut parts: Vec<El<'_>> = Vec::new();
    if enterprise {
        parts.push(input(
            field("User name", login.user.0.as_str(), false, true),
            |value| Message::JoinInput(JoinField::User, value),
            submit.clone(),
        ));
    }
    parts.push(input(
        field("Password", login.password.0.as_str(), true, !enterprise),
        |value| Message::JoinInput(JoinField::Password, value),
        submit.clone(),
    ));
    if enterprise {
        parts.push(
            row(vec![
                text::body("Check the server's certificate")
                    .width(Length::Fill)
                    .into(),
                toggler(login.check_certificate)
                    .on_toggle(Message::JoinCheck)
                    .into(),
            ])
            .into(),
        );
        if login.check_certificate {
            parts.push(input(
                field(
                    "Server name (optional)",
                    login.server.0.as_str(),
                    false,
                    false,
                ),
                |value| Message::JoinInput(JoinField::Server, value),
                submit.clone(),
            ));
            if login.server.0.trim().is_empty() {
                parts.push(warning(
                    "Without the server's name, anyone with a valid certificate can pose as this \
                     network."
                        .to_owned(),
                ));
            } else if !login.server_fits() {
                parts.push(text::caption("A whole name, such as radius.example.com").into());
            }
        } else {
            parts.push(warning(
                "Anyone can pose as this network and read your password.".to_owned(),
            ));
        }
        parts.push(
            widget::button::link("Other ways to sign in…")
                .on_press(Message::OpenSettings("wireless"))
                .into(),
        );
    }
    if let Some(error) = &login.error {
        parts.push(warning(error.clone()));
    }
    let label = if login.working {
        "Connecting…"
    } else {
        "Connect"
    };
    parts.push(buttons(Message::JoinCancel, label, submit));
    indented(form(parts))
}
