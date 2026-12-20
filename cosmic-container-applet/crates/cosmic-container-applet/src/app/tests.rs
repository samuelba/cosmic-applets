use std::os::unix::fs::PermissionsExt as _;

use cosmic::Application as _;
use cosmic_container_core::{Action, Event, Exit, Health, Kind, Usage};

use super::*;

const NOW: i64 = 1_750_000_000;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn container(name: &str, kind: Kind, state: State) -> Container {
    Container {
        engine: Engine::Docker,
        id: format!("{name}-id"),
        name: name.into(),
        image: "alpine".into(),
        kind,
        state,
        health: Health::None,
        exit: Exit::default(),
        ports: Vec::new(),
        addresses: Vec::new(),
        created: Some(at(NOW - 86_400 * 10)),
        started: Some(at(NOW - 3 * 3600)),
        finished: None,
    }
}

fn member(project: &str, service: &str, state: State, depends_on: &[&str]) -> Container {
    container(
        &format!("{project}-{service}-1"),
        Kind::Compose {
            project: project.into(),
            service: service.into(),
            depends_on: depends_on.iter().map(|s| (*s).to_owned()).collect(),
        },
        state,
    )
}

fn online(engine: Engine, containers: Vec<Container>) -> Runtime {
    let state = EngineState::default().apply(Update::Snapshot {
        version: "29.1".into(),
        containers,
    });
    Runtime::showing(engine, state)
}

fn app(containers: Vec<Container>) -> App {
    let mut app = App::with_config(Core::default(), Config::default());
    app.clock = Some(at(NOW));
    // With a popup, nothing is told by a notification.
    app.popup = Some(Id::unique());
    app.set_runtime(online(Engine::Docker, containers));
    app
}

fn failed() -> Result<Option<String>, Error> {
    Err(Error::Service("It broke.".into()))
}

fn die(container: &Container, code: i64) -> Message {
    Message::Engine(
        container.engine,
        Box::new(Update::Event(Event {
            id: container.id.clone(),
            name: container.name.clone(),
            action: Action::Die { code: Some(code) },
            time: NOW,
        })),
    )
}

#[test]
fn only_the_last_action_on_a_target_reports() {
    let mut app = app(Vec::new());
    let target = Target::Container(Engine::Docker, "web".into());
    app.busy.insert(target.clone(), 2);
    app.done(&target, 1, failed());
    assert!(app.is_busy(&target) && app.notes.is_empty());
    app.done(&target, 2, failed());
    assert!(!app.is_busy(&target));
    assert_eq!(app.notes[&target].text, "It broke.");
    assert!(app.notes[&target].problem);
    let _ = app.update(Message::Dismiss(target));
    assert!(app.notes.is_empty());
}

#[test]
fn a_cleanup_tells_what_it_freed() {
    let mut app = app(Vec::new());
    let _ = app.update(Message::Ask(Ask::Prune(Engine::Docker)));
    assert_eq!(app.ask, Some(Ask::Prune(Engine::Docker)));
    let _ = app.update(Message::Confirm);
    assert!(app.ask.is_none());
    let target = Target::Engine(Engine::Docker);
    let run = app.busy[&target];
    app.done(&target, run, Ok(Some("Freed 3 GB.".into())));
    assert_eq!(
        app.notes[&target],
        Note {
            text: "Freed 3 GB.".into(),
            problem: false
        }
    );
}

#[test]
fn a_notification_names_the_engine_a_cleanup_ran_on() {
    let cleanup = Target::Engine(Engine::Podman);
    assert_eq!(heading(&cleanup, true), "Podman cleaned up");
    assert_eq!(heading(&cleanup, false), "Podman could not clean up");
    assert_eq!(heading(&Target::All, false), NAME);
}

#[test]
fn asking_can_be_called_off() {
    let mut app = app(vec![container("web", Kind::Plain, State::Running)]);
    let _ = app.update(Message::Ask(Ask::StopAll));
    let _ = app.update(Message::CancelAsk);
    let _ = app.update(Message::Confirm);
    assert!(app.busy.is_empty());
    let _ = app.update(Message::Ask(Ask::StopAll));
    let _ = app.update(Message::Confirm);
    assert!(app.is_busy(&Target::All));
}

#[test]
fn stopping_everything_is_no_crash() {
    let web = container("web", Kind::Plain, State::Running);
    let mut app = app(vec![web.clone()]);
    app.config.notify_crash = false;
    let _ = app.update(Message::Ask(Ask::StopAll));
    let _ = app.update(Message::Confirm);
    let _ = app.update(die(&web, 137));
    assert!(!app.has_crashed(&web));
}

#[test]
fn a_stack_stops_in_reverse_and_its_deaths_are_expected() {
    let db = member("shop", "db", State::Running, &[]);
    let web = member("shop", "web", State::Running, &["db"]);
    let mut app = app(vec![db.clone(), web.clone()]);
    app.config.notify_crash = false;
    let _ = app.update(Message::ActStack(Engine::Docker, "shop".into(), Verb::Stop));
    assert!(app.is_busy(&Target::Stack(Engine::Docker, "shop".into())));
    let _ = app.update(die(&db, 137));
    let _ = app.update(die(&web, 143));
    assert!(!app.has_crashed(&db) && !app.has_crashed(&web));
}

#[test]
fn a_stack_leaves_its_hidden_members_alone() {
    let db = member("shop", "db", State::Running, &[]);
    let web = member("shop", "web", State::Running, &["db"]);
    let mut app = app(vec![db.clone(), web.clone()]);
    app.config.notify_crash = false;
    app.config.hidden = vec![db.name.clone()];
    let _ = app.update(Message::ActStack(Engine::Docker, "shop".into(), Verb::Stop));
    let _ = app.update(die(&db, 1));
    let _ = app.update(die(&web, 143));
    assert!(app.has_crashed(&db) && !app.has_crashed(&web));
}

#[test]
fn a_stop_that_failed_does_not_excuse_a_crash() {
    let web = container("web", Kind::Plain, State::Running);
    let mut app = app(vec![web.clone()]);
    app.config.notify_crash = false;
    let _ = app.update(Message::Act(Engine::Docker, web.id.clone(), Verb::Stop));
    let target = Target::Container(Engine::Docker, web.id.clone());
    let run = app.busy[&target];
    app.done(&target, run, failed());
    let _ = app.update(die(&web, 1));
    assert!(app.has_crashed(&web));
}

#[test]
fn a_crash_shows_until_dismissed_or_restarted() {
    let web = container("web", Kind::Plain, State::Exited);
    let mut app = app(vec![web.clone()]);
    app.config.notify_crash = false;
    let _ = app.update(die(&web, 3));
    assert!(app.has_crashed(&web));
    assert_eq!(app.look(), Look::Problem);
    assert!(app.tooltip().contains("1 crashed"));
    let _ = app.update(Message::DismissCrash(Engine::Docker, web.id.clone()));
    assert!(!app.has_crashed(&web));
    let _ = app.update(die(&web, 3));
    let _ = app.update(Message::Act(Engine::Docker, web.id.clone(), Verb::Start));
    assert!(!app.has_crashed(&web));
}

#[test]
fn the_panel_counts_what_runs_and_is_listed() {
    let mut sick = container("api", Kind::Plain, State::Running);
    sick.health = Health::Unhealthy;
    let mut app = app(vec![
        container("web", Kind::Plain, State::Running),
        container("old", Kind::Plain, State::Exited),
        member("shop", "db", State::Running, &[]),
        sick,
    ]);
    assert_eq!(app.running(), 3);
    assert_eq!(app.look(), Look::Problem);
    assert_eq!(app.tooltip(), "3 running · 1 unhealthy");
    app.config.hidden = vec!["api".into(), "shop".into()];
    assert_eq!(app.running(), 1);
    assert_eq!(app.look(), Look::Running);
    app.config.hidden.push("web".into());
    assert_eq!(app.look(), Look::Idle);
}

#[test]
fn engines_that_are_down_show_offline() {
    let mut app = app(Vec::new());
    let docker = app.runtimes.get_mut(&Engine::Docker).unwrap();
    docker.state = docker.state.apply(Update::Down(Error::Missing(
        "Docker is not running.".into(),
    )));
    assert_eq!(app.look(), Look::Offline);
    assert_eq!(app.tooltip(), "0 running\nDocker is not running.");
    app.runtimes.clear();
    assert_eq!(app.tooltip(), "Neither Docker nor Podman is set up.");
    assert_eq!(app.look(), Look::Idle);
}

#[test]
fn problems_name_their_engine_once() {
    let off = Error::Missing("Podman's socket is off.".into());
    assert_eq!(problem(Engine::Podman, &off), "Podman's socket is off.");
    let late = Error::Unreachable("timed out".into());
    assert_eq!(
        problem(Engine::Docker, &late),
        "Docker: The engine does not answer: timed out"
    );
}

#[test]
fn runtimes_follow_the_engines_found_and_turned_on() {
    let mut app = app(vec![container("web", Kind::Plain, State::Running)]);
    let podman = Found {
        engine: Engine::Podman,
        socket: "/run/user/1000/podman/podman.sock".into(),
        installed: true,
    };
    app.found.push(podman.clone());
    app.renew();
    assert_eq!(app.runtimes.len(), 2);
    assert_eq!(app.runtimes[&Engine::Docker].state.containers.len(), 1);
    app.config.engines_off = vec![Engine::Docker];
    app.renew();
    assert_eq!(app.runtimes.keys().collect::<Vec<_>>(), [&Engine::Podman]);
    app.found = vec![Found {
        installed: false,
        ..podman
    }];
    app.config.engines_off.clear();
    app.renew();
    assert!(app.runtimes.is_empty());
}

#[test]
fn a_started_socket_is_followed_anew() {
    let mut app = app(Vec::new());
    let target = Target::Socket(Engine::Docker);
    app.busy.insert(target.clone(), 1);
    app.done(&target, 1, Ok(None));
    let docker = &app.runtimes[&Engine::Docker];
    assert_eq!(docker.generation, 1);
    assert_eq!(docker.state.connection, Connection::Connecting);
}

fn programs(names: &[&str]) -> (tempfile::TempDir, Programs) {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        let file = dir.path().join(name);
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let programs = Programs::with_path(&dir.path().as_os_str().to_owned());
    (dir, programs)
}

#[test]
fn shells_open_in_the_terminal_found() {
    let dev = container("dev", Kind::Distrobox, State::Exited);
    let mut app = app(vec![dev.clone()]);
    let none = app.terminal_command(Engine::Docker, &dev.id, false);
    assert!(none.unwrap_err().contains("No terminal"));
    let (dir, programs) = programs(&["kitty", "distrobox", "docker"]);
    app.programs = programs;
    let bin = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let shell = app
        .terminal_command(Engine::Docker, &dev.id, false)
        .unwrap();
    assert_eq!(
        shell.argv,
        [bin("kitty"), bin("distrobox"), "enter".into(), "dev".into()]
    );
    assert_eq!(
        shell.env,
        [("DBX_CONTAINER_MANAGER".to_owned(), "docker".to_owned())]
    );
    app.config.terminal = "foot".into();
    let logs = app.terminal_command(Engine::Docker, &dev.id, true).unwrap();
    assert_eq!(logs.argv[..3], ["foot", "/bin/sh", "-c"]);
    assert_eq!(logs.argv[5..7], [bin("docker"), "logs".into()]);
    let gone = app.terminal_command(Engine::Docker, "nothing", true);
    assert_eq!(gone.unwrap_err(), "The container is gone.");
}

#[test]
fn a_shell_that_cannot_start_leaves_a_note() {
    let web = container("web", Kind::Plain, State::Running);
    let mut app = app(vec![web.clone()]);
    let _ = app.update(Message::Shell(Engine::Docker, web.id.clone()));
    let target = Target::Container(Engine::Docker, web.id.clone());
    assert!(app.notes[&target].problem);
    let _ = app.update(Message::Logs(Engine::Docker, web.id.clone()));
    assert!(app.notes[&target].text.contains("terminal"));
}

#[test]
fn the_details_line_tells_how_each_container_is() {
    let mut web = container("web", Kind::Plain, State::Running);
    web.health = Health::Starting;
    let mut old = container("old", Kind::Plain, State::Exited);
    old.exit.code = 143;
    old.finished = Some(at(NOW - 2 * 86_400));
    let new = container("new", Kind::Plain, State::Created);
    let mut app = app(vec![web.clone(), old.clone(), new.clone()]);
    let docker = app.runtimes.get_mut(&Engine::Docker).unwrap();
    docker.state.usage.insert(
        web.id.clone(),
        Usage {
            cpu: Some(2.13),
            memory: 122_000_000,
            memory_limit: 0,
        },
    );
    assert_eq!(
        view::detail(&app, &web),
        "Up 3 h · starting · 2.1 % · 122 MB"
    );
    assert_eq!(view::detail(&app, &old), "Stopped · 2 days ago");
    assert_eq!(view::detail(&app, &new), "Created 10 days ago");
}

#[test]
fn folds_pages_and_the_popup_close() {
    let mut app = app(Vec::new());
    let fold = Fold::Stopped(Section::Boxes);
    let _ = app.update(Message::Toggle(fold.clone()));
    assert!(app.is_open(&fold));
    let _ = app.update(Message::Toggle(fold.clone()));
    assert!(!app.is_open(&fold));
    let _ = app.update(Message::Page(Page::Settings));
    let _ = app.update(Message::Ask(Ask::StopAll));
    app.notes.insert(
        Target::All,
        Note {
            text: "x".into(),
            problem: true,
        },
    );
    let id = app.popup.unwrap();
    let _ = app.update(Message::PopupClosed(id));
    assert_eq!(app.page, Page::Main);
    assert!(app.ask.is_none() && app.notes.is_empty() && app.popup.is_none());
}

#[test]
fn every_page_draws() {
    let mut sick = member("shop", "web", State::Running, &["db"]);
    sick.health = Health::Unhealthy;
    let mut app = app(vec![
        container("dev", Kind::Distrobox, State::Running),
        container("old", Kind::Toolbox, State::Exited),
        container("solo", Kind::Plain, State::Created),
        member("shop", "db", State::Exited, &[]),
        sick,
    ]);
    app.config.hidden = vec!["gone".into()];
    app.ask = Some(Ask::Prune(Engine::Docker));
    for fold in [
        Fold::Stack(Engine::Docker, "shop".into()),
        Fold::Container(Engine::Docker, "dev-id".into()),
        Fold::Stopped(Section::Boxes),
    ] {
        let _ = app.update(Message::Toggle(fold));
    }
    for page in [Page::Main, Page::Settings, Page::Listed] {
        app.page = page;
        let _ = view::popup(&app);
    }
    app.config.fold_stopped = false;
    app.page = Page::Main;
    let _ = view::popup(&app);
}
