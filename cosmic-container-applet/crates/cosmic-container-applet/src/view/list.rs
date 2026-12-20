//! The popup's first page: each engine's trouble, the distroboxes, the compose stacks and the
//! other containers, and what the engines keep on disk.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, icon, space, text};
use cosmic_container_core::{
    Connection, Container, Disk, Engine, Error, Health, Stack, State, exit, format, group,
};

use super::{
    El, arrow, caption_line, column, dismissable, dot, fold_heading, heading_row, icon_button,
    indented, line, named_icon, note, row, section_heading, settings, two_lines,
};
use crate::app::{App, Ask, Fold, Message, Page, Section, Target, Verb, problem};
use crate::desktop::is_openable;
use crate::icons::{Tint, dot_tint};

pub(super) fn page(app: &App) -> El<'_> {
    let settings_button = widget::button::icon(icon::from_name("emblem-system-symbolic"))
        .on_press(Message::Page(Page::Settings))
        .into();
    let mut items = vec![heading_row("Containers", None, Some(settings_button))];
    items.extend(settings::update_rows(app));
    items.extend(engine_rows(app));
    let grouped = group(app.listed(), &app.config.pinned);
    if grouped.is_empty() && app.runtimes.values().any(|r| r.state.is_online()) {
        items.push(line());
        items.push(caption_line("There are no containers."));
    }
    let boxes = grouped
        .boxes
        .iter()
        .map(|container| (shown_first(app, container), container_rows(app, container)))
        .collect();
    items.extend(section(app, Section::Boxes, "Distroboxes", boxes));
    let stacks = grouped
        .stacks
        .iter()
        .map(|stack| {
            let first = stack.up() > 0 || app.config.is_pinned(&stack.project);
            (first, stack_rows(app, stack))
        })
        .collect();
    items.extend(section(app, Section::Stacks, "Compose stacks", stacks));
    let others = grouped
        .others
        .iter()
        .map(|container| (shown_first(app, container), container_rows(app, container)))
        .collect();
    items.extend(section(app, Section::Others, "Containers", others));
    items.extend(footer(app));
    column(items)
}

/// Whether a container stays out of the fold for those that do not run.
fn shown_first(app: &App, container: &Container) -> bool {
    container.is_up() || app.config.is_pinned(&container.name) || app.has_crashed(container)
}

fn engine_rows(app: &App) -> Vec<El<'_>> {
    if app.runtimes.is_empty() {
        let why = if app.found.iter().any(|found| found.installed) {
            "The engines are turned off in the settings."
        } else {
            "Neither Docker nor Podman is installed."
        };
        return vec![line(), caption_line(why)];
    }
    let mut items = Vec::new();
    for (engine, runtime) in &app.runtimes {
        match &runtime.state.connection {
            Connection::Online => {}
            Connection::Connecting => {
                items.push(caption_line(format!("Connecting to {}…", engine.name())));
            }
            Connection::Down(error) => {
                let mut parts = vec![
                    named_icon("dialog-warning-symbolic"),
                    text::caption(problem(*engine, error))
                        .width(Length::Fill)
                        .into(),
                ];
                if *engine == Engine::Podman && matches!(error, Error::Missing(_)) {
                    let target = Target::Socket(*engine);
                    parts.push(
                        widget::button::standard("Start")
                            .on_press_maybe(
                                (!app.is_busy(&target)).then_some(Message::StartSocket(*engine)),
                            )
                            .into(),
                    );
                }
                items.push(padded_control(row(parts)).into());
            }
        }
        items.extend(note(app, &Target::Socket(*engine)));
    }
    items
}

/// A section's heading and entries. Each entry says whether it stays out of the fold.
fn section<'a>(
    app: &'a App,
    section: Section,
    title: &'static str,
    entries: Vec<(bool, Vec<El<'a>>)>,
) -> Vec<El<'a>> {
    if entries.is_empty() {
        return Vec::new();
    }
    let mut items = vec![line(), section_heading(title)];
    if !app.config.fold_stopped {
        items.extend(entries.into_iter().flat_map(|(_, rows)| rows));
        return items;
    }
    let (first, folded): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(first, _)| *first);
    items.extend(first.into_iter().flat_map(|(_, rows)| rows));
    if !folded.is_empty() {
        let fold = Fold::Stopped(section);
        let open = app.is_open(&fold);
        items.push(fold_heading(
            format!("{} stopped", folded.len()),
            open,
            Message::Toggle(fold),
        ));
        if open {
            items.extend(folded.into_iter().flat_map(|(_, rows)| rows));
        }
    }
    items
}

/// The line under a container's name: how long it runs and what it uses, or how it ended.
pub fn detail(app: &App, container: &Container) -> String {
    let now = app.now();
    let mut parts = Vec::new();
    match container.state {
        State::Paused => parts.push("Paused".to_owned()),
        State::Restarting => parts.push("Restarting".to_owned()),
        State::Stopping => parts.push("Stopping".to_owned()),
        State::Running => parts.push(match container.started {
            Some(started) => format!("Up {}", format::span(started, now)),
            None => "Up".to_owned(),
        }),
        State::Created => parts.push(match container.created {
            Some(created) => format!("Created {}", format::ago(created, now)),
            None => "Created".to_owned(),
        }),
        State::Exited | State::Dead => {
            parts.push(exit::describe(&container.exit));
            if let Some(finished) = container.finished {
                parts.push(format::ago(finished, now));
            }
        }
    }
    match container.health {
        Health::Unhealthy => parts.push("unhealthy".to_owned()),
        Health::Starting => parts.push("starting".to_owned()),
        Health::Healthy | Health::None => {}
    }
    let usage = app
        .runtimes
        .get(&container.engine)
        .and_then(|runtime| runtime.state.usage.get(&container.id))
        .filter(|_| container.is_up());
    if let Some(usage) = usage {
        if let Some(cpu) = usage.cpu {
            parts.push(format::percent(cpu));
        }
        parts.push(format::bytes(usage.memory));
    }
    parts.join(" · ")
}

fn container_rows<'a>(app: &'a App, container: &'a Container) -> Vec<El<'a>> {
    let engine = container.engine;
    let id = container.id.clone();
    let target = Target::Container(engine, id.clone());
    let fold = Fold::Container(engine, id.clone());
    let open = app.is_open(&fold);
    let free = !app.is_busy(&target);
    let crashed = app.has_crashed(container);
    let mut parts = vec![
        dot(container.is_up(), dot_tint(container, crashed)),
        two_lines(container.name.clone(), detail(app, container)),
    ];
    if container.is_up() || container.kind.is_box() {
        parts.push(icon_button(
            "utilities-terminal-symbolic",
            "Open a shell",
            Some(Message::Shell(engine, id.clone())),
        ));
    }
    parts.push(if container.is_up() {
        icon_button(
            "media-playback-stop-symbolic",
            "Stop",
            free.then(|| Message::Act(engine, id.clone(), Verb::Stop)),
        )
    } else {
        icon_button(
            "media-playback-start-symbolic",
            "Start",
            free.then(|| Message::Act(engine, id.clone(), Verb::Start)),
        )
    });
    parts.push(arrow(open));
    let mut rows = vec![
        menu_button(row(parts))
            .on_press(Message::Toggle(fold))
            .into(),
    ];
    if crashed {
        rows.push(indented(dismissable(
            "dialog-warning-symbolic",
            "It stopped unexpectedly. Its logs may tell why.".to_owned(),
            Message::DismissCrash(engine, id),
        )));
    }
    rows.extend(note(app, &target).map(indented));
    if open {
        rows.extend(details(app, container).into_iter().map(indented));
    }
    rows
}

fn details<'a>(app: &'a App, container: &'a Container) -> Vec<El<'a>> {
    let engine = container.engine;
    let id = &container.id;
    let mut rows = vec![caption_line(format!(
        "{} · {}",
        container.image,
        engine.name()
    ))];
    if container.health != Health::None {
        let health = match container.health {
            Health::Healthy => "healthy",
            Health::Unhealthy => "unhealthy",
            Health::Starting | Health::None => "starting",
        };
        rows.push(caption_line(format!("Its health check says {health}.")));
    }
    for endpoint in container.endpoints() {
        let mut parts = vec![
            text::body(endpoint.address.clone())
                .width(Length::Fill)
                .into(),
        ];
        if let Some(url) = endpoint.url.filter(|url| is_openable(url)) {
            parts.push(icon_button(
                "web-browser-symbolic",
                "Open in the browser",
                Some(Message::OpenUrl(url)),
            ));
        }
        parts.push(icon_button(
            "edit-copy-symbolic",
            "Copy",
            Some(Message::Copy(endpoint.address)),
        ));
        rows.push(padded_control(row(parts)).into());
    }
    for address in &container.addresses {
        rows.push(
            padded_control(row(vec![
                two_lines(address.ip.clone(), address.network.clone()),
                icon_button(
                    "edit-copy-symbolic",
                    "Copy",
                    Some(Message::Copy(address.ip.clone())),
                ),
            ]))
            .into(),
        );
    }
    let free = !app.is_busy(&Target::Container(engine, id.clone()));
    let pinned = app.config.is_pinned(&container.name);
    let mut buttons: Vec<El<'a>> = Vec::new();
    if container.is_up() {
        buttons.push(
            widget::button::standard("Restart")
                .on_press_maybe(free.then(|| Message::Act(engine, id.clone(), Verb::Restart)))
                .into(),
        );
    }
    buttons.push(
        widget::button::standard("Logs")
            .on_press(Message::Logs(engine, id.clone()))
            .into(),
    );
    buttons.extend(pin_and_hide(&container.name, pinned));
    rows.push(padded_control(row(buttons)).into());
    for exported in app.apps.iter().filter(|a| a.container == container.name) {
        rows.push(
            menu_button(row(vec![
                named_icon("application-x-executable-symbolic"),
                text::body(exported.name.clone()).width(Length::Fill).into(),
            ]))
            .on_press(Message::Launch(engine, id.clone(), exported.argv.clone()))
            .into(),
        );
    }
    rows
}

fn pin_and_hide(name: &str, pinned: bool) -> [El<'static>; 2] {
    [
        widget::button::text(if pinned { "Unpin" } else { "Pin" })
            .on_press(Message::SetPinned(name.to_owned(), !pinned))
            .into(),
        widget::button::text("Hide")
            .on_press(Message::SetHidden(name.to_owned(), true))
            .into(),
    ]
}

fn stack_tint(app: &App, stack: &Stack<'_>) -> Option<Tint> {
    let crashed = stack.members.iter().any(|member| app.has_crashed(member));
    if crashed || stack.is_unhealthy() {
        Some(Tint::Destructive)
    } else if stack.up() == stack.members.len() {
        Some(Tint::Success)
    } else if stack.up() > 0 {
        Some(Tint::Warning)
    } else {
        None
    }
}

fn stack_rows<'a>(app: &'a App, stack: &Stack<'a>) -> Vec<El<'a>> {
    let engine = stack.engine;
    let project = stack.project.clone();
    let target = Target::Stack(engine, project.clone());
    let fold = Fold::Stack(engine, project.clone());
    let open = app.is_open(&fold);
    let free = !app.is_busy(&target);
    let up = stack.up();
    let mut parts = vec![
        dot(up > 0, stack_tint(app, stack)),
        two_lines(project.clone(), stack.summary()),
    ];
    if up < stack.members.len() {
        parts.push(icon_button(
            "media-playback-start-symbolic",
            "Start the stack",
            free.then(|| Message::ActStack(engine, project.clone(), Verb::Start)),
        ));
    }
    if up > 0 {
        parts.push(icon_button(
            "media-playback-stop-symbolic",
            "Stop the stack",
            free.then(|| Message::ActStack(engine, project.clone(), Verb::Stop)),
        ));
    }
    parts.push(arrow(open));
    let mut rows = vec![
        menu_button(row(parts))
            .on_press(Message::Toggle(fold))
            .into(),
    ];
    rows.extend(note(app, &target).map(indented));
    if open {
        let mut buttons: Vec<El<'a>> = Vec::new();
        if up > 0 {
            buttons.push(
                widget::button::standard("Restart")
                    .on_press_maybe(
                        free.then(|| Message::ActStack(engine, project.clone(), Verb::Restart)),
                    )
                    .into(),
            );
        }
        buttons.extend(pin_and_hide(&project, app.config.is_pinned(&project)));
        rows.push(indented(padded_control(row(buttons))));
        for member in &stack.members {
            rows.extend(container_rows(app, member).into_iter().map(indented));
        }
    }
    rows
}

/// What the engines keep on disk, and the buttons for everything at once.
fn footer(app: &App) -> Vec<El<'_>> {
    let mut items = Vec::new();
    for (engine, runtime) in &app.runtimes {
        let Some(disk) = runtime
            .state
            .disk
            .as_ref()
            .filter(|_| runtime.state.is_online())
        else {
            continue;
        };
        let target = Target::Engine(*engine);
        let free = !app.is_busy(&target);
        items.push(
            padded_control(row(vec![
                two_lines(
                    format!("{} uses {}", engine.name(), format::bytes(disk.total())),
                    format!(
                        "Images {} · Build cache {} · Volumes {}",
                        format::bytes(disk.images.total),
                        format::bytes(disk.build_cache.total),
                        format::bytes(disk.volumes.total),
                    ),
                ),
                widget::tooltip(
                    widget::button::standard("Clean up")
                        .on_press_maybe(free.then_some(Message::Ask(Ask::Prune(*engine)))),
                    text::caption(clean_up_tooltip(*engine)),
                    widget::tooltip::Position::Top,
                )
                .into(),
            ]))
            .into(),
        );
        if !free {
            items.push(cleaning_line());
        }
        items.extend(note(app, &target));
    }
    let running = app.running();
    if running > 0 {
        items.push(
            padded_control(row(vec![
                text::body(format!("{running} running"))
                    .width(Length::Fill)
                    .into(),
                widget::button::standard("Stop all")
                    .on_press_maybe(
                        (!app.is_busy(&Target::All)).then_some(Message::Ask(Ask::StopAll)),
                    )
                    .into(),
            ]))
            .into(),
        );
    }
    items.extend(note(app, &Target::All));
    items.extend(ask_rows(app));
    if !items.is_empty() {
        items.insert(0, line());
    }
    items
}

fn ask_rows(app: &App) -> Vec<El<'_>> {
    let Some(ask) = app.ask else {
        return Vec::new();
    };
    let (question, confirm) = match ask {
        Ask::Prune(engine) => {
            let disk = app
                .runtimes
                .get(&engine)
                .and_then(|runtime| runtime.state.disk.as_ref());
            (clean_up_question(engine, disk), "Clean up")
        }
        Ask::StopAll => (
            format!("Stop the {} containers that run?", app.running()),
            "Stop all",
        ),
    };
    vec![
        caption_line(question),
        padded_control(row(vec![
            space::horizontal().width(Length::Fill).into(),
            widget::button::standard("Cancel")
                .on_press(Message::CancelAsk)
                .into(),
            widget::button::destructive(confirm)
                .on_press(Message::Confirm)
                .into(),
        ]))
        .into(),
    ]
}

fn cleaning_line() -> El<'static> {
    padded_control(row(vec![
        widget::indeterminate_circular().size(16.0).into(),
        text::caption("Cleaning up… This can take a few minutes.")
            .width(Length::Fill)
            .into(),
    ]))
    .into()
}

fn clean_up_tooltip(engine: Engine) -> &'static str {
    match engine {
        Engine::Docker => "Removes untagged images and unused build cache",
        Engine::Podman => "Removes untagged images",
    }
}

/// Podman prunes no build cache of its own, so only Docker's question names one.
fn clean_up_question(engine: Engine, disk: Option<&Disk>) -> String {
    let what = match engine {
        Engine::Docker => match disk.map(|disk| disk.build_cache.reclaimable) {
            Some(bytes) if bytes > 0 => format!(
                "untagged images and about {} of unused build cache",
                format::bytes(bytes)
            ),
            _ => "untagged images and unused build cache".to_owned(),
        },
        Engine::Podman => "untagged images".to_owned(),
    };
    format!(
        "Remove {}'s {what}? Containers, volumes and tagged images are kept.",
        engine.name()
    )
}

#[cfg(test)]
mod tests {
    use cosmic_container_core::{Disk, Engine, Size};

    use super::{clean_up_question, clean_up_tooltip};

    fn disk(build_cache_reclaimable: u64) -> Disk {
        Disk {
            build_cache: Size {
                count: 3,
                total: 2_000_000_000,
                reclaimable: build_cache_reclaimable,
            },
            ..Disk::default()
        }
    }

    #[test]
    fn the_tooltip_names_what_goes_on_each_engine() {
        assert_eq!(
            clean_up_tooltip(Engine::Docker),
            "Removes untagged images and unused build cache"
        );
        assert_eq!(clean_up_tooltip(Engine::Podman), "Removes untagged images");
    }

    #[test]
    fn the_question_tells_what_goes_and_what_stays() {
        assert_eq!(
            clean_up_question(Engine::Docker, Some(&disk(1_200_000_000))),
            "Remove Docker's untagged images and about 1.2 GB of unused build cache? \
             Containers, volumes and tagged images are kept."
        );
        assert_eq!(
            clean_up_question(Engine::Podman, Some(&disk(1_200_000_000))),
            "Remove Podman's untagged images? Containers, volumes and tagged images are kept."
        );
    }

    #[test]
    fn the_question_leaves_out_a_build_cache_size_it_does_not_know() {
        let expected = "Remove Docker's untagged images and unused build cache? \
                        Containers, volumes and tagged images are kept.";
        assert_eq!(clean_up_question(Engine::Docker, Some(&disk(0))), expected);
        assert_eq!(clean_up_question(Engine::Docker, None), expected);
    }
}
