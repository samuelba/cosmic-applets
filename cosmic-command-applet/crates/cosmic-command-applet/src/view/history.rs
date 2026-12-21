//! The last runs, and what one of them wrote.

use std::time::{SystemTime, UNIX_EPOCH};

use cosmic::applet::padded_control;
use cosmic::iced::Length;
use cosmic::widget::{self, text};
use cosmic_command_core::{Kind, Run, Tint};

use super::{
    El, caption_line, column, heading_row, icon_button, line, menu_row, row, section_heading,
    tinted_icon, two_lines,
};
use crate::app::{App, Message};

/// How long ago `started_ms` was, in a few words.
pub fn ago(started_ms: i64, now_ms: i64) -> String {
    let seconds = (now_ms - started_ms).max(0) / 1000;
    match seconds {
        0..60 => "just now".to_owned(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86_400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86_400),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

fn status_icon(run: &Run) -> El<'static> {
    if run.outcome.is_ok() {
        tinted_icon("emblem-ok-symbolic", Some(Tint::Success))
    } else {
        tinted_icon("dialog-warning-symbolic", Some(Tint::Destructive))
    }
}

pub(super) fn page(app: &App) -> El<'_> {
    let clear = icon_button(
        "edit-clear-all-symbolic",
        "Clear the history",
        (!app.history.is_empty()).then_some(Message::ClearHistory),
    );
    let mut items = vec![heading_row("Run history".to_owned(), true, Some(clear))];
    if app.history.is_empty() {
        items.push(caption_line("Nothing has run yet."));
    }
    let now = now_ms();
    for run in &app.history {
        let detail = format!("{} · {}", run.summary(), ago(run.started_ms, now));
        items.push(menu_row(
            row(vec![status_icon(run), two_lines(run.label.clone(), detail)]),
            Message::ShowOutput(Box::new(run.clone())),
            false,
        ));
    }
    column(items)
}

/// One stream of output, in a box of fixed-width text.
fn output_block(title: &'static str, output: &str) -> Vec<El<'static>> {
    vec![
        section_heading(title),
        padded_control(
            widget::container(
                text::body(output.trim_end().to_owned())
                    .font(cosmic::font::mono())
                    .size(12)
                    .width(Length::Fill),
            )
            .padding(8)
            .class(cosmic::theme::Container::Card)
            .width(Length::Fill),
        )
        .into(),
    ]
}

pub(super) fn output_page(app: &App) -> El<'_> {
    let Some(run) = &app.output else {
        return column(vec![heading_row("Output".to_owned(), true, None)]);
    };
    let both = match (run.stdout.trim().is_empty(), run.stderr.trim().is_empty()) {
        (false, false) => format!("{}\n{}", run.stdout.trim_end(), run.stderr.trim_end()),
        (false, true) => run.stdout.trim_end().to_owned(),
        _ => run.stderr.trim_end().to_owned(),
    };
    let copy = icon_button(
        "edit-copy-symbolic",
        "Copy the output",
        run.has_output().then(|| Message::Copy(both)),
    );
    let mut items = vec![
        heading_row(run.label.clone(), true, Some(copy)),
        padded_control(row(vec![
            status_icon(run),
            text::body(format!(
                "{} · {}",
                run.summary(),
                ago(run.started_ms, now_ms())
            ))
            .width(Length::Fill)
            .into(),
        ]))
        .into(),
    ];
    if !run.stderr.trim().is_empty() {
        items.extend(output_block("Errors", &run.stderr));
    }
    if !run.stdout.trim().is_empty() {
        items.extend(output_block("Output", &run.stdout));
    }
    if !run.has_output() {
        items.push(caption_line("It wrote nothing."));
    }
    if let Some(item) = app.menu.find(&run.item_id)
        && let Kind::Command(_) = item.kind
    {
        items.push(line());
        items.push(
            padded_control(row(vec![
                widget::button::standard("Run again")
                    .on_press(Message::Activate(item.id.clone()))
                    .into(),
                widget::button::standard("Run in a terminal")
                    .on_press(Message::RunInTerminal(item.id.clone()))
                    .into(),
            ]))
            .into(),
        );
    }
    column(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_in_words() {
        assert_eq!(ago(0, 5_000), "just now");
        assert_eq!(ago(0, 125_000), "2 min ago");
        assert_eq!(ago(0, 7_300_000), "2 h ago");
        assert_eq!(ago(0, 3 * 86_400_000), "3 d ago");
        assert_eq!(ago(10, 0), "just now");
    }
}
