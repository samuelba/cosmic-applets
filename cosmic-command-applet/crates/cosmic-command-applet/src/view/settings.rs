//! The applet's own settings, and the rows about a new version.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, text};
use cosmic_applet_update::InstallKind;

use super::{
    El, caption_line, column, heading_row, indented, line, named_icon, row, section_heading,
    toggle_line,
};
use crate::app::{APPLET, App, Message, PROJECT_URL};

/// A text field under its label, saved as it is typed.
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

pub(super) fn page(app: &App) -> El<'_> {
    let config = &app.config;
    let mut items = vec![
        heading_row("Settings".to_owned(), true, None),
        section_heading("Panel"),
        field(
            "Icon",
            "The applet's own, or an icon name",
            &config.panel_icon,
            Message::SetPanelIcon,
        ),
        field(
            "Text beside the icon",
            "None",
            &config.panel_text,
            Message::SetPanelText,
        ),
        field(
            "Or the output of a command",
            "e.g. date +%H:%M",
            &config.panel_command,
            Message::SetPanelCommand,
        ),
        toggle_line(
            "Color the icon when a command fails",
            config.panel_colors,
            Box::new(Message::SetPanelColors),
        ),
        line(),
        section_heading("Running"),
        toggle_line(
            "Notify when a command works, too",
            config.notify_success,
            Box::new(Message::SetNotifySuccess),
        ),
        field("Shell", "/bin/sh -c", &config.shell, Message::SetShell),
        caption_line("bash -ic reads ~/.bashrc, for its functions and aliases"),
    ];
    items.extend(terminal_rows(app));
    items.push(line());
    items.push(section_heading("Menu"));
    if let Some(path) = &app.menu_path {
        items.push(caption_line(path.display().to_string()));
    }
    items.push(
        padded_control(row(vec![
            widget::button::standard("Edit the menu")
                .on_press(Message::EditMenu)
                .into(),
            widget::button::standard("Open the file")
                .on_press(Message::OpenMenuFile)
                .into(),
        ]))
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
            text::caption(format!("Commands applet {}", APPLET.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

/// A check mark on the chosen terminal, the first found when the user chose none.
fn terminal_rows(app: &App) -> Vec<El<'_>> {
    let chosen = app.config.terminal.trim();
    let mut options = vec![(String::from("The first one found"), String::new())];
    let mut terminals = app.programs.terminals();
    if !chosen.is_empty() && !terminals.iter().any(|terminal| terminal == chosen) {
        terminals.push(chosen.to_owned());
    }
    options.extend(terminals.into_iter().map(|terminal| {
        let name = terminal
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();
        (name, terminal)
    }));
    let mut items = vec![section_heading("Terminal")];
    items.extend(options.into_iter().map(|(name, value)| {
        let mut parts: Vec<El<'_>> = vec![indented(text::body(name).width(Length::Fill), 1)];
        if value == chosen {
            parts.push(named_icon("object-select-symbolic"));
        }
        menu_button(row(parts))
            .on_press(Message::SetTerminal(value))
            .into()
    }));
    items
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
