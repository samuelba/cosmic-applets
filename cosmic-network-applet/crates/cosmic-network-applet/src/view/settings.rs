//! The applet's own settings, and the rows about a new version.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, text};
use cosmic_applet_update::InstallKind;

use super::{El, caption_line, column, heading_row, line, row, toggle_line};
use crate::app::{APPLET, App, Message, PROJECT_URL};

pub(super) fn page(app: &App) -> El<'_> {
    column(vec![
        heading_row("Settings", true, None),
        toggle_line(
            "Look for updates",
            app.config.check_updates,
            Some(Box::new(Message::SetCheckUpdates)),
        ),
        toggle_line(
            "Show the Wi-Fi name in the panel",
            app.config.show_wifi_name,
            Some(Box::new(Message::SetShowWifiName)),
        ),
        line(),
        menu_button(row(vec![
            text::caption(format!("Network applet {}", APPLET.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    ])
}

fn with_button(title: String, button: El<'_>) -> El<'_> {
    padded_control(row(vec![
        text::body(title).width(Length::Fill).into(),
        button,
    ]))
    .into()
}

pub(super) fn update_rows(app: &App) -> Vec<El<'_>> {
    let update = &app.update;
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
