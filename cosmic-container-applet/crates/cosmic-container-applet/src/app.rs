//! The applet: its state, what each message does, and the panel button.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::window::Id;
use cosmic::iced::{Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_container_core::{
    Connection, Container, Engine, EngineState, Error, Notice, Stack, State, Update, format,
};
use cosmic_container_engine::discover::{self, Found};
use cosmic_container_engine::{Api, service};
use jiff::Timestamp;
use semver::Version;

use crate::apps;
use crate::config::{self, Config};
use crate::desktop::{notify, open_url};
use crate::engines::Runtime;
use crate::exec::{self, Programs};
use crate::icons::Look;
use crate::view;

pub const APP_ID: &str = "dev.samuelba.CosmicContainerApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-container-applet";
/// How often to see whether the six-hourly look for an update is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);
const NAME: &str = "Containers";

/// The popup's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Boxes,
    Stacks,
    Others,
}

/// The parts that fold open. All start folded.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fold {
    /// A container's details, by ID.
    Container(Engine, String),
    /// A stack's members, by project.
    Stack(Engine, String),
    /// The containers of a section that do not run.
    Stopped(Section),
}

/// What an action works on. A new action on it takes the place of the last one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Container(Engine, String),
    Stack(Engine, String),
    /// Cleaning up the engine's disk.
    Engine(Engine),
    /// Starting the engine's socket.
    Socket(Engine),
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Start,
    Stop,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
    /// Which containers and stacks the popup lists, and which come first.
    Listed,
}

/// An action that waits for the user to confirm it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Prune(Engine),
    StopAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notify {
    Crash,
    Unhealthy,
}

/// What came of the last action on a target, until dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub problem: bool,
}

#[derive(Debug)]
pub struct Upgrade {
    pub kind: InstallKind,
    pub available: Option<Release>,
    pub installing: bool,
    pub error: Option<String>,
}

pub struct App {
    core: Core,
    popup: Option<Id>,
    pub page: Page,
    config_handler: Option<cosmic_config::Config>,
    pub config: Config,
    /// What this computer has of each engine.
    pub found: Vec<Found>,
    /// The engines followed.
    pub runtimes: BTreeMap<Engine, Runtime>,
    /// Whether the popup is open, for the engines to read usage meanwhile.
    looking: Arc<AtomicBool>,
    pub toggled: HashSet<Fold>,
    /// The run of the action going on, by what it works on.
    pub busy: BTreeMap<Target, u64>,
    pub notes: BTreeMap<Target, Note>,
    runs: u64,
    pub ask: Option<Ask>,
    /// The apps the distroboxes exported.
    pub apps: Vec<apps::App>,
    pub programs: Programs,
    pub upgrade: Upgrade,
    /// The time the popup counts ages from, fixed for pictures and tests.
    pub clock: Option<Timestamp>,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("popup", &self.popup)
            .field("page", &self.page)
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    Config(Config),
    Engine(Engine, Box<Update>),
    Tick,
    Toggle(Fold),
    Page(Page),
    Act(Engine, String, Verb),
    ActStack(Engine, String, Verb),
    Done(Target, u64, Result<Option<String>, Error>),
    Dismiss(Target),
    /// The user saw that the container crashed.
    DismissCrash(Engine, String),
    Shell(Engine, String),
    Logs(Engine, String),
    /// Starts an app that the box with this ID exported.
    Launch(Engine, String, Vec<String>),
    OpenUrl(String),
    Copy(String),
    Ask(Ask),
    Confirm,
    CancelAsk,
    StartSocket(Engine),
    SetShowCount(bool),
    SetPanelColors(bool),
    SetFoldStopped(bool),
    SetNotify(Notify, bool),
    SetEngine(Engine, bool),
    SetTerminal(String),
    SetHidden(String, bool),
    SetPinned(String, bool),
    SetCheckUpdates(bool),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

/// Whether `config` lists `container`: neither it nor its stack is hidden.
fn lists(config: &Config, container: &Container) -> bool {
    !config.is_hidden(&container.name)
        && !container
            .project()
            .is_some_and(|project| config.is_hidden(project))
}

/// What is wrong with an engine, naming it.
/// The title of the notification that tells how an action on `target` went.
fn heading(target: &Target, worked: bool) -> String {
    match (target, worked) {
        (Target::Engine(engine), true) => format!("{} cleaned up", engine.name()),
        (Target::Engine(engine), false) => format!("{} could not clean up", engine.name()),
        _ => NAME.to_owned(),
    }
}

pub fn problem(engine: Engine, error: &Error) -> String {
    let text = error.to_string();
    if text.contains(engine.name()) {
        text
    } else {
        format!("{}: {text}", engine.name())
    }
}

async fn run(api: &Api, id: &str, verb: Verb) -> Result<(), Error> {
    match verb {
        Verb::Start => api.start(id).await,
        Verb::Stop => api.stop(id).await,
        Verb::Restart => api.restart(id).await,
    }
}

impl App {
    fn save<T>(
        &mut self,
        set: impl FnOnce(&mut Config, &cosmic_config::Config) -> Result<T, cosmic_config::Error>,
    ) {
        let Some(handler) = &self.config_handler else {
            tracing::warn!("the applet's config cannot be saved");
            return;
        };
        if let Err(error) = set(&mut self.config, handler) {
            tracing::warn!(%error, "cannot save the applet's config");
        }
    }

    /// The runtimes for the engines found and turned on. One whose socket stays keeps what it
    /// knows.
    fn renew(&mut self) {
        let mut runtimes = BTreeMap::new();
        for found in &self.found {
            if !found.installed || !self.config.is_engine_on(found.engine) {
                continue;
            }
            let runtime = match self.runtimes.remove(&found.engine) {
                Some(old) if old.found.socket == found.socket => Runtime {
                    found: found.clone(),
                    ..old
                },
                _ => Runtime::new(found.clone()),
            };
            runtimes.insert(found.engine, runtime);
        }
        self.runtimes = runtimes;
    }

    /// Reads again what this computer has, as the popup opens.
    fn look_around(&mut self) {
        self.found = discover::sockets();
        self.renew();
        self.programs = Programs::current();
        self.apps = apps::folder()
            .map(|folder| apps::exported(&folder))
            .unwrap_or_default();
    }

    pub fn now(&self) -> Timestamp {
        self.clock.unwrap_or_else(Timestamp::now)
    }

    pub fn is_open(&self, fold: &Fold) -> bool {
        self.toggled.contains(fold)
    }

    pub fn is_busy(&self, target: &Target) -> bool {
        self.busy.contains_key(target)
    }

    pub fn is_listed(&self, container: &Container) -> bool {
        lists(&self.config, container)
    }

    /// The listed containers of all engines.
    pub fn listed(&self) -> impl Iterator<Item = &Container> {
        self.runtimes
            .values()
            .flat_map(|runtime| &runtime.state.containers)
            .filter(|container| self.is_listed(container))
    }

    pub fn has_crashed(&self, container: &Container) -> bool {
        self.runtimes
            .get(&container.engine)
            .is_some_and(|runtime| runtime.watchdog.has_crashed(&container.id))
    }

    pub fn needs_attention(&self, container: &Container) -> bool {
        container.is_unhealthy()
            || container.state == State::Restarting
            || self.has_crashed(container)
    }

    pub fn running(&self) -> usize {
        self.listed().filter(|container| container.is_up()).count()
    }

    pub fn look(&self) -> Look {
        if self
            .listed()
            .any(|container| self.needs_attention(container))
        {
            Look::Problem
        } else if !self.runtimes.is_empty()
            && self
                .runtimes
                .values()
                .all(|runtime| matches!(runtime.state.connection, Connection::Down(_)))
        {
            Look::Offline
        } else if self.running() > 0 {
            Look::Running
        } else {
            Look::Idle
        }
    }

    pub fn tooltip(&self) -> String {
        if self.runtimes.is_empty() {
            return "Neither Docker nor Podman is set up.".to_owned();
        }
        let count = |test: &dyn Fn(&Container) -> bool| self.listed().filter(|c| test(c)).count();
        let mut parts = vec![format!("{} running", self.running())];
        let unhealthy = count(&|c| c.is_unhealthy());
        if unhealthy > 0 {
            parts.push(format!("{unhealthy} unhealthy"));
        }
        let crashed = count(&|c| self.has_crashed(c));
        if crashed > 0 {
            parts.push(format!("{crashed} crashed"));
        }
        let mut lines = vec![parts.join(" · ")];
        for (engine, runtime) in &self.runtimes {
            if let Connection::Down(error) = &runtime.state.connection {
                lines.push(problem(*engine, error));
            }
        }
        lines.join("\n")
    }

    fn engine_update(&mut self, engine: Engine, update: Update) {
        let Some(runtime) = self.runtimes.get_mut(&engine) else {
            return;
        };
        let Some(notice) = runtime.apply(update) else {
            return;
        };
        let listed = match runtime.state.container(notice.id()) {
            Some(container) => lists(&self.config, container),
            None => !self.config.is_hidden(notice.name()),
        };
        let wanted = match notice {
            Notice::Crashed { .. } => self.config.notify_crash,
            Notice::Unhealthy { .. } => self.config.notify_unhealthy,
        };
        if listed && wanted && cosmic_applet_notice::leads(APPLET.name) {
            notify(&notice.summary(), &notice.body());
        }
    }

    fn act(&mut self, engine: Engine, id: String, verb: Verb) -> Task<Message> {
        let now = self.now().as_second();
        let Some(runtime) = self.runtimes.get_mut(&engine) else {
            return Task::none();
        };
        if verb != Verb::Start {
            runtime.watchdog.expect(&id, now);
        }
        runtime.watchdog.dismiss(&id);
        let api = runtime.api.clone();
        let target = Target::Container(engine, id.clone());
        self.start(
            target,
            async move { run(&api, &id, verb).await.map(|()| None) },
        )
    }

    /// Acts on a stack's members one after the other: those a service depends on start first
    /// and stop last.
    fn act_on_stack(&mut self, engine: Engine, project: String, verb: Verb) -> Task<Message> {
        let now = self.now().as_second();
        let config = &self.config;
        let Some(runtime) = self.runtimes.get_mut(&engine) else {
            return Task::none();
        };
        let stack = Stack {
            engine,
            project: project.clone(),
            members: runtime
                .state
                .containers
                .iter()
                .filter(|container| container.project() == Some(project.as_str()))
                .filter(|container| lists(config, container))
                .collect(),
        };
        let order = stack.start_order();
        let ids: Vec<String> = match verb {
            Verb::Start => order
                .iter()
                .filter(|c| !c.is_up())
                .map(|c| c.id.clone())
                .collect(),
            Verb::Stop => order
                .iter()
                .rev()
                .filter(|c| c.is_up())
                .map(|c| c.id.clone())
                .collect(),
            Verb::Restart => order.iter().map(|c| c.id.clone()).collect(),
        };
        for id in &ids {
            if verb != Verb::Start {
                runtime.watchdog.expect(id, now);
            }
            runtime.watchdog.dismiss(id);
        }
        let api = runtime.api.clone();
        self.start(Target::Stack(engine, project), async move {
            for id in ids {
                run(&api, &id, verb).await?;
            }
            Ok(None)
        })
    }

    fn stop_all(&mut self) -> Task<Message> {
        let now = self.now().as_second();
        let up: Vec<(Engine, String)> = self
            .listed()
            .filter(|container| container.is_up())
            .map(|container| (container.engine, container.id.clone()))
            .collect();
        let mut jobs = Vec::new();
        for (engine, id) in up {
            if let Some(runtime) = self.runtimes.get_mut(&engine) {
                runtime.watchdog.expect(&id, now);
                jobs.push((runtime.api.clone(), id));
            }
        }
        self.start(Target::All, async move {
            let stops = jobs.iter().map(|(api, id)| api.stop(id));
            let results = futures::future::join_all(stops).await;
            results.into_iter().collect::<Result<Vec<()>, Error>>()?;
            Ok(None)
        })
    }

    fn prune(&mut self, engine: Engine) -> Task<Message> {
        let Some(api) = self.runtimes.get(&engine).map(|r| r.api.clone()) else {
            return Task::none();
        };
        self.start(Target::Engine(engine), async move {
            let freed = api.prune().await?;
            Ok(Some(format!("Freed {}.", format::bytes(freed))))
        })
    }

    fn start<F>(&mut self, target: Target, action: F) -> Task<Message>
    where
        F: Future<Output = Result<Option<String>, Error>> + Send + 'static,
    {
        self.runs += 1;
        let run = self.runs;
        self.notes.remove(&target);
        self.busy.insert(target.clone(), run);
        cosmic::task::future(async move { Message::Done(target, run, action.await) })
    }

    fn done(&mut self, target: &Target, run: u64, result: Result<Option<String>, Error>) {
        // Another action on it has started since, and that one will tell how it went.
        if self.busy.get(target) != Some(&run) {
            return;
        }
        self.busy.remove(target);
        if let (Target::Container(engine, id), Err(_)) = (target, &result)
            && let Some(runtime) = self.runtimes.get_mut(engine)
        {
            runtime.watchdog.unexpect(id);
        }
        if let (Target::Socket(engine), Ok(_)) = (target, &result)
            && let Some(runtime) = self.runtimes.get_mut(engine)
        {
            runtime.generation += 1;
            runtime.state = EngineState::default();
        }
        match result {
            Ok(None) => {}
            Ok(Some(text)) => {
                if self.popup.is_none() {
                    notify(&heading(target, true), &text);
                }
                let note = Note {
                    text,
                    problem: false,
                };
                self.notes.insert(target.clone(), note);
            }
            Err(error) if self.popup.is_some() => self.note_problem(target.clone(), &error),
            Err(error) => notify(&heading(target, false), &error.to_string()),
        }
    }

    fn note_problem(&mut self, target: Target, problem: &impl ToString) {
        let note = Note {
            text: problem.to_string(),
            problem: true,
        };
        self.notes.insert(target, note);
    }

    fn container(&self, engine: Engine, id: &str) -> Result<&Container, String> {
        self.runtimes
            .get(&engine)
            .and_then(|runtime| runtime.state.container(id))
            .ok_or_else(|| "The container is gone.".to_owned())
    }

    /// The command that shows the container's shell, or its logs, in a terminal.
    pub fn terminal_command(
        &self,
        engine: Engine,
        id: &str,
        logs: bool,
    ) -> Result<exec::Command, String> {
        let container = self.container(engine, id)?;
        let terminal = self
            .programs
            .terminal(&self.config.terminal)
            .ok_or_else(|| "No terminal was found. Choose one in the settings.".to_owned())?;
        let command = if logs {
            exec::logs(&self.programs, container)?
        } else {
            exec::shell(&self.programs, container)?
        };
        Ok(exec::in_terminal(&terminal, command, engine))
    }

    fn spawn(&mut self, target: Target, command: Result<exec::Command, String>) {
        match command.and_then(|command| command.spawn()) {
            Ok(()) => {
                self.notes.remove(&target);
            }
            Err(problem) => self.note_problem(target, &problem),
        }
    }

    fn set_notify(&mut self, kind: Notify, on: bool) {
        self.save(|config, handler| match kind {
            Notify::Crash => config.set_notify_crash(handler, on),
            Notify::Unhealthy => config.set_notify_unhealthy(handler, on),
        });
    }

    fn update_due(&self) -> bool {
        if !self.config.check_updates || self.upgrade.installing {
            return false;
        }
        let last = (self.config.last_update_check > 0)
            .then(|| UNIX_EPOCH + Duration::from_secs(self.config.last_update_check));
        cosmic_applet_update::due(last, SystemTime::now())
    }

    /// The installed version is newer than the running one: a restart finishes the update.
    pub fn restart_pending(&self) -> Option<&Version> {
        match &self.upgrade.kind {
            InstallKind::Script {
                installed: Some(installed),
            } => {
                let running = Version::parse(APPLET.version).ok()?;
                (installed > &running).then_some(installed)
            }
            _ => None,
        }
    }

    fn update_checked(&mut self, result: Result<Option<Release>, UpdateError>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        self.save(|config, handler| config.set_last_update_check(handler, now));
        match result {
            Ok(Some(release)) => {
                let version = release.version.to_string();
                if self.config.notified_version != version && APPLET.claim_notice(&release.version)
                {
                    notify(
                        &format!("Containers applet {version} is available"),
                        "Open the Containers applet to update.",
                    );
                    self.save(|config, handler| config.set_notified_version(handler, version));
                }
                self.upgrade.available = Some(release);
            }
            Ok(None) => self.upgrade.available = None,
            Err(error) => tracing::info!(%error, "cannot look for a new release"),
        }
    }

    /// An applet with these settings and no config handler, for pictures and tests.
    pub fn with_config(core: Core, config: Config) -> Self {
        Self {
            core,
            popup: None,
            page: Page::Main,
            config_handler: None,
            config,
            found: Vec::new(),
            runtimes: BTreeMap::new(),
            looking: Arc::new(AtomicBool::new(false)),
            toggled: HashSet::new(),
            busy: BTreeMap::new(),
            notes: BTreeMap::new(),
            runs: 0,
            ask: None,
            apps: Vec::new(),
            programs: Programs::default(),
            upgrade: Upgrade {
                kind: InstallKind::Other,
                available: None,
                installing: false,
                error: None,
            },
            clock: None,
        }
    }

    /// Puts an engine's runtime in place, for pictures and tests.
    pub fn set_runtime(&mut self, runtime: Runtime) {
        self.found.retain(|found| found.engine != runtime.engine());
        self.found.push(runtime.found.clone());
        self.runtimes.insert(runtime.engine(), runtime);
    }
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, (): ()) -> (Self, Task<Message>) {
        let (config_handler, config) = config::load(APP_ID);
        let mut app = Self::with_config(core, config);
        app.config_handler = config_handler;
        let running = std::env::current_exe().ok();
        app.upgrade.kind = APPLET.install_kind(running.as_deref());
        app.found = discover::sockets();
        app.renew();
        let task = if app.update_due() {
            cosmic::task::message(Message::CheckUpdate)
        } else {
            Task::none()
        };
        (app, task)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.looking.store(false, Ordering::Relaxed);
                    self.page = Page::Main;
                    self.notes.clear();
                    self.ask = None;
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Config(config) => {
                self.config = config;
                self.renew();
            }
            Message::Engine(engine, update) => self.engine_update(engine, *update),
            Message::Tick => {
                if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::Toggle(fold) => {
                if !self.toggled.remove(&fold) {
                    self.toggled.insert(fold);
                }
            }
            Message::Page(page) => self.page = page,
            Message::Act(engine, id, verb) => return self.act(engine, id, verb),
            Message::ActStack(engine, project, verb) => {
                return self.act_on_stack(engine, project, verb);
            }
            Message::Done(target, run, result) => self.done(&target, run, result),
            Message::Dismiss(target) => {
                self.notes.remove(&target);
            }
            Message::DismissCrash(engine, id) => {
                if let Some(runtime) = self.runtimes.get_mut(&engine) {
                    runtime.watchdog.dismiss(&id);
                }
            }
            Message::Shell(engine, id) => {
                let command = self.terminal_command(engine, &id, false);
                self.spawn(Target::Container(engine, id), command);
            }
            Message::Logs(engine, id) => {
                let command = self.terminal_command(engine, &id, true);
                self.spawn(Target::Container(engine, id), command);
            }
            Message::Launch(engine, id, argv) => {
                let command = exec::in_terminal(&[], argv, engine);
                self.spawn(Target::Container(engine, id), Ok(command));
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::Copy(text) => return cosmic::iced::clipboard::write(text),
            Message::Ask(ask) => self.ask = Some(ask),
            Message::CancelAsk => self.ask = None,
            Message::Confirm => match self.ask.take() {
                Some(Ask::Prune(engine)) => return self.prune(engine),
                Some(Ask::StopAll) => return self.stop_all(),
                None => {}
            },
            Message::StartSocket(engine) => {
                return self.start(Target::Socket(engine), async {
                    service::start_podman_socket(None).await.map(|()| None)
                });
            }
            Message::SetShowCount(show) => {
                self.save(|config, handler| config.set_show_count(handler, show));
            }
            Message::SetPanelColors(colored) => {
                self.save(|config, handler| config.set_panel_colors(handler, colored));
            }
            Message::SetFoldStopped(fold) => {
                self.save(|config, handler| config.set_fold_stopped(handler, fold));
            }
            Message::SetNotify(kind, on) => self.set_notify(kind, on),
            Message::SetEngine(engine, on) => {
                let off = self.config.with_engine(engine, on);
                self.save(|config, handler| config.set_engines_off(handler, off));
                self.renew();
            }
            Message::SetTerminal(terminal) => {
                self.save(|config, handler| config.set_terminal(handler, terminal));
            }
            Message::SetHidden(name, hidden) => {
                let names = config::toggled(&self.config.hidden, &name, hidden);
                self.save(|config, handler| config.set_hidden(handler, names));
            }
            Message::SetPinned(name, pinned) => {
                let names = config::toggled(&self.config.pinned, &name, pinned);
                self.save(|config, handler| config.set_pinned(handler, names));
            }
            Message::SetCheckUpdates(check) => {
                self.save(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.upgrade.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::CheckUpdate => {
                return cosmic::task::future(async {
                    Message::UpdateChecked(APPLET.check().await)
                });
            }
            Message::UpdateChecked(result) => self.update_checked(result),
            Message::InstallUpdate => {
                let Some(release) = self.upgrade.available.clone() else {
                    return Task::none();
                };
                self.upgrade.installing = true;
                self.upgrade.error = None;
                return cosmic::task::future(async move {
                    Message::UpdateInstalled(APPLET.install(release.version).await)
                });
            }
            Message::UpdateInstalled(result) => {
                self.upgrade.installing = false;
                match result {
                    Ok(()) => return cosmic::task::message(Message::Restart),
                    Err(error) => self.upgrade.error = Some(error.to_string()),
                }
            }
            Message::CheckReplaced => {
                if APPLET.replaced(&self.upgrade.kind) {
                    cosmic_applet_update::restart();
                }
            }
            Message::Restart => cosmic_applet_update::restart(),
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            cosmic::iced::time::every(UPDATE_TICK).map(|_| Message::Tick),
            self.core
                .watch_config::<Config>(APP_ID)
                .map(|update| Message::Config(update.config)),
        ];
        for runtime in self.runtimes.values() {
            subscriptions.push(
                runtime
                    .watch(&self.looking)
                    .subscription()
                    .map(|(engine, update)| Message::Engine(engine, Box::new(update))),
            );
        }
        if matches!(self.upgrade.kind, InstallKind::Script { .. }) {
            subscriptions.push(
                cosmic::iced::time::every(cosmic_applet_update::REPLACED_EVERY)
                    .map(|_| Message::CheckReplaced),
            );
        }
        Subscription::batch(subscriptions)
    }

    fn view(&self) -> Element<'_, Message> {
        let open = self.popup;
        let count = self.config.show_count.then(|| self.running());
        let button = view::panel::button(
            self.look(),
            count,
            self.config.panel_colors,
            &self.core.applet,
        )
        .on_press_with_rectangle(move |offset, bounds| {
            if let Some(id) = open {
                return Message::Surface(destroy_popup(id));
            }
            Message::Surface(app_popup::<App>(
                |_| cosmic::surface::action::LiveSettings::default(),
                move |state: &mut App| {
                    let id = Id::unique();
                    state.popup = Some(id);
                    state.looking.store(true, Ordering::Relaxed);
                    state.look_around();
                    let mut settings = state.core.applet.get_popup_settings(
                        state.core.main_window_id().unwrap_or(Id::NONE),
                        id,
                        None,
                        None,
                        None,
                    );
                    settings.positioner.anchor_rect = rect(offset, bounds);
                    settings
                },
                Some(Box::new(|state: &App| {
                    Element::from(state.core.applet.popup_container(view::popup(state)))
                        .map(cosmic::Action::App)
                })),
            ))
        });
        let applet = &self.core.applet;
        let tooltip = applet.applet_tooltip(
            button,
            self.tooltip(),
            self.popup.is_some(),
            Message::Surface,
            None,
        );
        // Without this, the panel gives the button room for its icon only.
        applet.autosize_window(tooltip).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

#[allow(clippy::cast_possible_truncation)]
fn rect(offset: cosmic::iced::Vector, bounds: Rectangle) -> Rectangle<i32> {
    Rectangle {
        x: (bounds.x - offset.x) as i32,
        y: (bounds.y - offset.y) as i32,
        width: bounds.width as i32,
        height: bounds.height as i32,
    }
}

#[cfg(test)]
mod tests;
