//! The applet's own settings, which containers the popup lists, and the rows about a new
//! version.

use std::collections::BTreeMap;

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, text};
use cosmic_applet_update::InstallKind;
use cosmic_container_core::Kind;

use super::{
    El, OnToggle, caption_line, column, heading_row, icon_button, indented, line, named_icon, row,
    section_heading, toggle_line, two_lines,
};
use crate::app::{APPLET, App, Message, Notify, PROJECT_URL, Page};

pub(super) fn page(app: &App) -> El<'_> {
    let config = &app.config;
    let mut items = vec![
        heading_row("Settings", Some(Page::Main), None),
        toggle_line(
            "Show how many containers run",
            config.show_count,
            Box::new(Message::SetShowCount),
        ),
        toggle_line(
            "Color the icon when a container needs attention",
            config.panel_colors,
            Box::new(Message::SetPanelColors),
        ),
        toggle_line(
            "Fold the containers that do not run",
            config.fold_stopped,
            Box::new(Message::SetFoldStopped),
        ),
        menu_button(row(vec![
            text::body("Containers to list").width(Length::Fill).into(),
            named_icon("go-next-symbolic"),
        ]))
        .on_press(Message::Page(Page::Listed))
        .into(),
    ];
    items.extend(engine_rows(app));
    items.extend(terminal_rows(app));
    items.push(line());
    items.push(section_heading("Notify when"));
    for (label, kind, on) in [
        (
            "A container stops unexpectedly",
            Notify::Crash,
            config.notify_crash,
        ),
        (
            "A container turns unhealthy",
            Notify::Unhealthy,
            config.notify_unhealthy,
        ),
    ] {
        let toggle: OnToggle<'_> = Box::new(move |on| Message::SetNotify(kind, on));
        items.push(toggle_line(label, on, toggle));
    }
    items.push(line());
    items.push(toggle_line(
        "Look for updates",
        config.check_updates,
        Box::new(Message::SetCheckUpdates),
    ));
    items.push(
        menu_button(row(vec![
            text::caption(format!("Containers applet {}", APPLET.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

fn engine_rows(app: &App) -> Vec<El<'_>> {
    let installed: Vec<_> = app.found.iter().filter(|found| found.installed).collect();
    if installed.is_empty() {
        return Vec::new();
    }
    let mut items = vec![line(), section_heading("Engines")];
    for found in installed {
        let engine = found.engine;
        items.push(
            padded_control(row(vec![
                two_lines(engine.name().to_owned(), found.socket.display().to_string()),
                widget::toggler(app.config.is_engine_on(engine))
                    .on_toggle(move |on| Message::SetEngine(engine, on))
                    .into(),
            ]))
            .into(),
        );
    }
    items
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
    let mut items = vec![line(), section_heading("Terminal for shells and logs")];
    items.extend(options.into_iter().map(|(name, value)| {
        let mut parts: Vec<El<'_>> = vec![indented(text::body(name).width(Length::Fill))];
        if value == chosen {
            parts.push(named_icon("object-select-symbolic"));
        }
        menu_button(row(parts))
            .on_press(Message::SetTerminal(value))
            .into()
    }));
    items
}

/// The names the popup can list: each container's, or its stack's, with what it is.
fn names(app: &App) -> BTreeMap<String, &'static str> {
    let mut names = BTreeMap::new();
    for container in app
        .runtimes
        .values()
        .flat_map(|runtime| &runtime.state.containers)
    {
        let (name, kind) = match &container.kind {
            Kind::Compose { project, .. } => (project.clone(), "Compose stack"),
            Kind::Distrobox => (container.name.clone(), "Distrobox"),
            Kind::Toolbox => (container.name.clone(), "Toolbox"),
            Kind::Plain => (container.name.clone(), "Container"),
        };
        names.insert(name, kind);
    }
    for name in app.config.hidden.iter().chain(&app.config.pinned) {
        names.entry(name.clone()).or_insert("Not there now");
    }
    names
}

/// Which containers and stacks the popup lists, and which it lists first.
pub(super) fn listed_page(app: &App) -> El<'_> {
    let mut items = vec![
        heading_row("Containers to list", Some(Page::Settings), None),
        caption_line("Pinned ones come first. Ones not listed still run."),
    ];
    for (name, kind) in names(app) {
        let pinned = app.config.is_pinned(&name);
        let listed = !app.config.is_hidden(&name);
        let pin = if pinned {
            icon_button(
                "starred-symbolic",
                "Unpin",
                Some(Message::SetPinned(name.clone(), false)),
            )
        } else {
            icon_button(
                "non-starred-symbolic",
                "Pin",
                Some(Message::SetPinned(name.clone(), true)),
            )
        };
        let toggled = name.clone();
        items.push(
            padded_control(row(vec![
                two_lines(name, kind.to_owned()),
                pin,
                widget::toggler(listed)
                    .on_toggle(move |on| Message::SetHidden(toggled.clone(), !on))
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
