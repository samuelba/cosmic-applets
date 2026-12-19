//! A server in the popup: how it is, its folders, devices, requests and recent changes.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget;
use cosmic_syncthing_client::service::{Command, UnitState};
use cosmic_syncthing_core::{Change, ChangeAction, Device, Folder, ServerState, format};
use jiff::Timestamp;

use super::{
    El, caption_line, fold_heading, icon_button, idle, indented, list, named_icon, notice, row,
    two_lines,
};
use crate::app::{App, Fold, Message, Target};
use crate::config::ServerConfig;
use crate::icons;
use crate::servers::Runtime;

/// How many recent changes are listed.
const RECENT: usize = 10;

pub(super) fn section<'a>(
    app: &'a App,
    config: &'a ServerConfig,
    runtime: &'a Runtime,
    several: bool,
) -> Vec<El<'a>> {
    let id = &config.id;
    let state = &runtime.state;
    let open = !several || app.is_open(&Fold::Server(id.clone()));
    let mut items = vec![header(config, runtime, several.then_some(open))];
    items.extend(notice(app, &Target::Server(id.clone())));
    if !open {
        return items;
    }
    items.extend(actions(app, config, runtime));
    if config.local {
        items.extend(notice(app, &Target::Service));
    }
    if !state.is_online() {
        return items;
    }
    items.extend(pending(state, runtime));
    items.extend(folders(app, config, runtime));
    items.extend(devices(app, id, state));
    items.extend(recent(app, id, runtime));
    items
}

fn header<'a>(config: &'a ServerConfig, runtime: &Runtime, fold: Option<bool>) -> El<'a> {
    let state = &runtime.state;
    let status = state.status(&config.hidden_folders);
    let mut summary = state.summary(&config.hidden_folders);
    if state.is_online() && (state.rates.down >= 1.0 || state.rates.up >= 1.0) {
        summary = format!(
            "{summary} · ↓{} ↑{}",
            format::rate(state.rates.down),
            format::rate(state.rates.up)
        );
    }
    let mut parts = vec![
        widget::icon(icons::status(status)).size(24).into(),
        two_lines(config.name.clone(), summary),
    ];
    if let Some(open) = fold {
        parts.push(super::arrow(open));
        return menu_button(row(parts))
            .on_press(Message::Toggle(Fold::Server(config.id.clone())))
            .into();
    }
    padded_control(row(parts)).into()
}

fn actions<'a>(app: &App, config: &'a ServerConfig, runtime: &Runtime) -> Option<El<'a>> {
    let id = &config.id;
    let state = &runtime.state;
    let free = idle(app, &Target::Server(id.clone()));
    let mut buttons: Vec<El<'a>> = Vec::new();
    if state.is_online() {
        let all_paused = !state.devices.is_empty() && state.devices.iter().all(|d| d.paused);
        buttons.push(if all_paused {
            icon_button(
                "media-playback-start-symbolic",
                "Resume all devices",
                free.then(|| Message::PauseAll(id.clone(), false)),
            )
        } else {
            icon_button(
                "media-playback-pause-symbolic",
                "Pause all devices",
                free.then(|| Message::PauseAll(id.clone(), true)),
            )
        });
        buttons.push(icon_button(
            "view-refresh-symbolic",
            "Rescan all folders",
            free.then(|| Message::Rescan(id.clone(), None)),
        ));
    }
    if config.local && app.unit != UnitState::Missing {
        let free = idle(app, &Target::Service);
        let (name, tip, command) = match app.unit {
            UnitState::Active => ("system-shutdown-symbolic", "Stop Syncthing", Command::Stop),
            _ => ("system-run-symbolic", "Start Syncthing", Command::Start),
        };
        buttons.push(icon_button(
            name,
            tip,
            (free && app.unit != UnitState::Changing).then_some(Message::RunService(command)),
        ));
        if app.unit == UnitState::Active {
            buttons.push(icon_button(
                "system-reboot-symbolic",
                "Restart Syncthing",
                free.then_some(Message::RunService(Command::Restart)),
            ));
        }
    }
    if let Some(url) = runtime.web_ui() {
        buttons.push(
            widget::button::text("Web UI")
                .on_press(Message::OpenUrl(url))
                .into(),
        );
    }
    if buttons.is_empty() {
        return None;
    }
    let mut parts = vec![widget::Space::new().width(Length::Fill).into()];
    parts.extend(buttons);
    Some(padded_control(row(parts)).into())
}

fn pending<'a>(state: &ServerState, runtime: &Runtime) -> Vec<El<'a>> {
    let message = runtime.web_ui().map(Message::OpenUrl);
    let device_lines = state.pending.devices.iter().map(|device| {
        let name = if device.name.is_empty() {
            cosmic_syncthing_core::model::short_id(&device.id).to_owned()
        } else {
            device.name.clone()
        };
        (format!("{name} wants to connect"), device.address.clone())
    });
    let folder_lines = state.pending.folders.iter().map(|folder| {
        let by: Vec<&str> = folder
            .offered_by
            .iter()
            .map(|id| {
                state
                    .device(id)
                    .map_or_else(|| cosmic_syncthing_core::model::short_id(id), Device::name)
            })
            .collect();
        let name = if folder.label.is_empty() {
            &folder.id
        } else {
            &folder.label
        };
        (
            format!("{name} is offered"),
            format!("by {}", by.join(", ")),
        )
    });
    device_lines
        .chain(folder_lines)
        .map(|(title, detail)| {
            menu_button(row(vec![
                named_icon("dialog-question-symbolic"),
                two_lines(title, detail),
            ]))
            .on_press_maybe(message.clone())
            .into()
        })
        .collect()
}

fn folders<'a>(app: &'a App, config: &'a ServerConfig, runtime: &'a Runtime) -> Vec<El<'a>> {
    let id = &config.id;
    let state = &runtime.state;
    let listed = state.listed_folders(&config.hidden_folders, app.config.only_attention);
    let fold = Fold::Folders(id.clone());
    let open = app.is_open(&fold);
    let title = if app.config.only_attention {
        format!("Folders that need attention ({})", listed.len())
    } else {
        format!("Folders ({})", listed.len())
    };
    let mut items = vec![fold_heading(title, open, Message::Toggle(fold))];
    if !open {
        return items;
    }
    if listed.is_empty() {
        items.push(caption_line(if app.config.only_attention {
            "Every folder is up to date."
        } else {
            "No folder is listed."
        }));
        return items;
    }
    let rows = listed
        .into_iter()
        .flat_map(|folder| folder_rows(app, id, runtime, folder))
        .collect();
    items.push(list(rows));
    items
}

fn folder_detail(folder: &Folder) -> String {
    if folder.paused {
        return "Paused".to_owned();
    }
    if folder.has_errors() {
        let count = folder
            .errors
            .len()
            .max(usize::try_from(folder.summary.pull_errors).unwrap_or(0));
        return if count == 1 {
            "1 file cannot be synced".to_owned()
        } else {
            format!("{count} files cannot be synced")
        };
    }
    let state = folder.summary.state.label();
    if folder.is_syncing() && folder.summary.need_bytes > 0 {
        return format!(
            "{state} · {} left",
            format::bytes(folder.summary.need_bytes)
        );
    }
    state.to_owned()
}

fn folder_status(folder: &Folder) -> cosmic_syncthing_core::Status {
    use cosmic_syncthing_core::Status;
    if folder.paused {
        Status::Paused
    } else if folder.has_errors() {
        Status::Error
    } else if folder.is_syncing() || folder.summary.state.is_scanning() {
        Status::Syncing
    } else {
        Status::Idle
    }
}

fn folder_rows<'a>(
    app: &'a App,
    server: &str,
    runtime: &Runtime,
    folder: &'a Folder,
) -> Vec<El<'a>> {
    let target = Target::Folder(server.to_owned(), folder.id.clone());
    let free = idle(app, &target);
    let errors = Fold::Errors(server.to_owned(), folder.id.clone());
    let symbol = match folder_status(folder) {
        cosmic_syncthing_core::Status::Idle => named_icon("object-select-symbolic"),
        status => widget::icon(icons::status(status)).size(16).into(),
    };
    let mut parts = vec![
        symbol,
        two_lines(folder.name().to_owned(), folder_detail(folder)),
    ];
    if runtime.local_files && !folder.path.is_empty() {
        parts.push(icon_button(
            "folder-open-symbolic",
            "Open the folder",
            Some(Message::OpenPath(folder.path.clone())),
        ));
    }
    if !folder.paused {
        parts.push(icon_button(
            "view-refresh-symbolic",
            "Rescan",
            free.then(|| Message::Rescan(server.to_owned(), Some(folder.id.clone()))),
        ));
    }
    parts.push(if folder.paused {
        icon_button(
            "media-playback-start-symbolic",
            "Resume",
            free.then(|| Message::PauseFolder(server.to_owned(), folder.id.clone(), false)),
        )
    } else {
        icon_button(
            "media-playback-pause-symbolic",
            "Pause",
            free.then(|| Message::PauseFolder(server.to_owned(), folder.id.clone(), true)),
        )
    });
    let line = row(parts);
    let mut rows = vec![if folder.errors.is_empty() {
        indented(padded_control(line))
    } else {
        indented(menu_button(line).on_press(Message::Toggle(errors.clone())))
    }];
    if let Some(progress) = folder.progress().filter(|_| !folder.paused) {
        rows.push(indented(padded_control(
            widget::determinate_linear(progress)
                .width(Length::Fill)
                .girth(4.0),
        )));
    }
    rows.extend(notice(app, &target));
    if app.is_open(&errors) {
        for error in folder.errors.iter().take(RECENT) {
            rows.push(indented(indented(padded_control(two_lines(
                error.path.clone(),
                error.error.clone(),
            )))));
        }
        if folder.errors.len() > RECENT {
            rows.push(indented(caption_line(format!(
                "and {} more, in the Web UI",
                folder.errors.len() - RECENT
            ))));
        }
    }
    rows
}

fn devices<'a>(app: &'a App, server: &str, state: &'a ServerState) -> Vec<El<'a>> {
    let listed: Vec<&Device> = state
        .listed_devices()
        .into_iter()
        .filter(|device| device.id != state.my_id)
        .collect();
    if listed.is_empty() {
        return Vec::new();
    }
    let fold = Fold::Devices(server.to_owned());
    let open = app.is_open(&fold);
    let connected = listed.iter().filter(|device| device.connected()).count();
    let mut items = vec![fold_heading(
        format!("Devices ({connected} of {} connected)", listed.len()),
        open,
        Message::Toggle(fold),
    )];
    if !open {
        return items;
    }
    let rows = listed
        .into_iter()
        .flat_map(|device| device_rows(app, server, device))
        .collect();
    items.push(list(rows));
    items
}

fn device_detail(device: &Device) -> String {
    if device.paused {
        return "Paused".to_owned();
    }
    let Some(connection) = &device.connection else {
        return "Not connected".to_owned();
    };
    let mut detail = connection.route().label().to_owned();
    if let Some(completion) = device.completion.filter(|c| *c < 100.0) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = completion.floor() as u8;
        detail = format!(
            "{detail} · {percent} % synced, {} left",
            format::bytes(device.need_bytes)
        );
    } else {
        detail = format!("{detail} · Up to date");
    }
    detail
}

fn device_rows<'a>(app: &'a App, server: &str, device: &'a Device) -> Vec<El<'a>> {
    let target = Target::Device(server.to_owned(), device.id.clone());
    let free = idle(app, &target);
    let toggle = if device.paused {
        icon_button(
            "media-playback-start-symbolic",
            "Resume",
            free.then(|| Message::PauseDevice(server.to_owned(), device.id.clone(), false)),
        )
    } else {
        icon_button(
            "media-playback-pause-symbolic",
            "Pause",
            free.then(|| Message::PauseDevice(server.to_owned(), device.id.clone(), true)),
        )
    };
    let mut rows = vec![indented(padded_control(row(vec![
        named_icon("computer-symbolic"),
        two_lines(device.name().to_owned(), device_detail(device)),
        toggle,
    ])))];
    rows.extend(notice(app, &target));
    rows
}

fn recent<'a>(app: &'a App, server: &str, runtime: &'a Runtime) -> Vec<El<'a>> {
    let state = &runtime.state;
    if state.recent.is_empty() {
        return Vec::new();
    }
    let fold = Fold::Recent(server.to_owned());
    let open = app.is_open(&fold);
    let mut items = vec![fold_heading(
        "Recent changes".to_owned(),
        open,
        Message::Toggle(fold),
    )];
    if !open {
        return items;
    }
    let now = Timestamp::now();
    let rows = state
        .recent
        .iter()
        .take(RECENT)
        .map(|change| change_row(runtime, change, now))
        .collect();
    items.push(list(rows));
    items
}

fn change_row<'a>(runtime: &Runtime, change: &Change, now: Timestamp) -> El<'a> {
    let state = &runtime.state;
    let folder = state.folder(&change.folder);
    let symbol = match change.action {
        ChangeAction::Added => "list-add-symbolic",
        ChangeAction::Modified => "edit-symbolic",
        ChangeAction::Deleted => "edit-delete-symbolic",
    };
    let file = change
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&change.path)
        .to_owned();
    let folder_name = folder.map_or(change.folder.as_str(), Folder::name);
    let by = if change.local {
        "This device"
    } else {
        state.device_name(&change.by).unwrap_or(&change.by)
    };
    let detail = format!(
        "{} · {folder_name} · {by} · {}",
        change.action.label(),
        format::ago(change.time, now)
    );
    let line = row(vec![named_icon(symbol), two_lines(file, detail)]);
    let path = folder
        .filter(|folder| runtime.local_files && !folder.path.is_empty())
        .filter(|_| change.action != ChangeAction::Deleted)
        .map(|folder| format!("{}/{}", folder.path.trim_end_matches('/'), change.path));
    indented(menu_button(line).on_press_maybe(path.map(Message::OpenPath)))
}
