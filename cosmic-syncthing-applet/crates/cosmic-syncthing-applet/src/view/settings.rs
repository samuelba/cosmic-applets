//! The applet's own settings, which folders each server lists, and the rows about a new version.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, text};
use cosmic_applet_update::InstallKind;

use super::{
    El, OnToggle, caption_line, column, heading_row, line, named_icon, row, toggle_line, two_lines,
};
use crate::app::{APPLET, App, Message, Notify, PROJECT_URL, Page};
use crate::config::{PanelExtra, PanelMode};

pub(super) fn page(app: &App) -> El<'_> {
    let config = &app.config;
    let mut items = vec![
        heading_row("Settings", Some(Page::Main), None),
        caption_line("Servers"),
    ];
    items.extend(server_rows(app));
    items.push(line());
    items.extend(choices(
        "Icons in the panel",
        &[
            ("One for all servers", PanelMode::Overall),
            ("One for each server", PanelMode::PerServer),
        ],
        config.panel_mode,
        Message::SetPanelMode,
    ));
    items.extend(choices(
        "Beside them while syncing",
        &[
            ("Nothing", PanelExtra::Nothing),
            ("Percent", PanelExtra::Percent),
            ("Speed", PanelExtra::Rate),
        ],
        config.panel_extra,
        Message::SetPanelExtra,
    ));
    items.push(toggle_line(
        "Color the icons by how the servers are",
        config.panel_colors,
        Some(Box::new(Message::SetPanelColors)),
    ));
    items.push(toggle_line(
        "List only folders that need attention",
        config.only_attention,
        Some(Box::new(Message::SetOnlyAttention)),
    ));
    items.push(line());
    items.push(caption_line("Notify when"));
    items.extend(notify_rows(app));
    items.push(line());
    items.push(toggle_line(
        "Look for updates",
        config.check_updates,
        Some(Box::new(Message::SetCheckUpdates)),
    ));
    items.push(
        menu_button(row(vec![
            text::caption(format!("Syncthing applet {}", APPLET.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

fn server_rows(app: &App) -> Vec<El<'_>> {
    let config = &app.config;
    let mut items = Vec::new();
    for server in &config.servers {
        let detail = if server.local {
            "This computer's Syncthing".to_owned()
        } else {
            server.url.clone()
        };
        let id = server.id.clone();
        items.push(
            padded_control(row(vec![
                two_lines(server.name.clone(), detail),
                super::icon_button(
                    "folder-symbolic",
                    "Folders to list",
                    Some(Message::Page(Page::Folders(server.id.clone()))),
                ),
                super::icon_button(
                    "edit-symbolic",
                    "Change",
                    Some(Message::EditServer(Some(server.id.clone()))),
                ),
                widget::toggler(server.enabled)
                    .on_toggle(move |on| Message::SetEnabled(id.clone(), on))
                    .into(),
            ]))
            .into(),
        );
    }
    let mut buttons: Vec<El<'_>> = vec![
        widget::button::standard("Add a server")
            .on_press(Message::EditServer(None))
            .into(),
    ];
    if !config.servers.iter().any(|server| server.local) {
        buttons.push(
            widget::button::standard("Find this computer's Syncthing")
                .on_press(Message::DetectLocal)
                .into(),
        );
    }
    items.push(padded_control(row(buttons)).into());
    items
}

fn notify_rows(app: &App) -> Vec<El<'_>> {
    let config = &app.config;
    let mut items = Vec::new();
    for (label, kind, on) in [
        ("A folder has errors", Notify::Errors, config.notify_errors),
        (
            "A device or folder asks to join",
            Notify::Pending,
            config.notify_pending,
        ),
        (
            "A folder finished syncing",
            Notify::Finished,
            config.notify_finished,
        ),
        (
            "A device goes offline",
            Notify::Offline,
            config.notify_offline,
        ),
    ] {
        let toggle: OnToggle<'_> = Box::new(move |on| Message::SetNotify(kind, on));
        items.push(toggle_line(label, on, Some(toggle)));
    }
    items
}

/// A heading over its options, with a check mark on the chosen one.
fn choices<'a, T: Copy + PartialEq + 'a>(
    label: &'a str,
    options: &[(&'a str, T)],
    chosen: T,
    message: fn(T) -> Message,
) -> Vec<El<'a>> {
    let mut items = vec![padded_control(text::body(label)).into()];
    items.extend(options.iter().map(|&(name, value)| {
        let mut parts: Vec<El<'a>> = vec![super::indented(text::body(name).width(Length::Fill))];
        if value == chosen {
            parts.push(named_icon("object-select-symbolic"));
        }
        menu_button(row(parts)).on_press(message(value)).into()
    }));
    items
}

/// Which folders of a server the popup lists.
pub(super) fn folders_page<'a>(app: &'a App, server: &'a str) -> El<'a> {
    let name = app
        .config
        .server(server)
        .map_or(server, |server| server.name.as_str());
    let mut items = vec![heading_row(name, Some(Page::Settings), None)];
    let Some(runtime) = app
        .runtimes
        .get(server)
        .filter(|runtime| runtime.state.is_online())
    else {
        items.push(caption_line("The folders show once the server answers."));
        return column(items);
    };
    let hidden = app.hidden(server);
    let mut folders: Vec<_> = runtime.state.folders.iter().collect();
    folders.sort_by_cached_key(|folder| folder.name().to_lowercase());
    for folder in folders {
        let shown = !hidden.contains(&folder.id);
        let server = server.to_owned();
        let id = folder.id.clone();
        items.push(
            padded_control(row(vec![
                named_icon("folder-symbolic"),
                two_lines(folder.name().to_owned(), folder.path.clone()),
                widget::toggler(shown)
                    .on_toggle(move |on| Message::SetHidden(server.clone(), id.clone(), !on))
                    .into(),
            ]))
            .into(),
        );
    }
    column(items)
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
