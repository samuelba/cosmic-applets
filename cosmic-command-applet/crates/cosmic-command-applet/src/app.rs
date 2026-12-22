//! The applet: its state, what each message does, and the panel button.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::keyboard::{self, Key, key::Named};
use cosmic::iced::window::Id;
use cosmic::iced::{Rectangle, Subscription};
use cosmic::surface::action::{app_layer_shell, app_popup, destroy_layer_shell, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_command_core::filter::{self, Hit};
use cosmic_command_core::menu::CHECK_TIMEOUT;
use cosmic_command_core::{
    Item, Kind, Menu, Notify, Open, Outcome, Run, ShowOutcome, ToggleState, file, history, toggles,
    tree,
};
use cosmic_command_runner::{Job, Programs, Runner, terminal};
use semver::Version;
use tokio::sync::{Semaphore, oneshot};

use crate::config::{self, Config};
use crate::desktop::{notify, open_url};
use crate::icons::Look;
use crate::{ipc, menu_watch, view};

pub const APP_ID: &str = "dev.samuelba.CosmicCommandApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-command-applet";
/// How often to see whether the six-hourly look for an update is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);
const NAME: &str = "Commands";
/// How long a toggle's on or off command may take.
const SWITCH_TIMEOUT: Duration = Duration::from_secs(30);
/// How many checks and live labels run at a time.
const PROBES_AT_ONCE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
    History,
    /// What a run wrote.
    Output,
}

/// A command that runs in the background.
pub struct Running {
    /// Which run of the item it is, so that the end of an older one is not taken for it.
    pub run: u64,
    pub started: Instant,
    cancel: Option<oneshot::Sender<()>>,
}

impl fmt::Debug for Running {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Running")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

/// What came of the last use of an item, until dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub problem: bool,
    /// The run, when there is output to show.
    pub run: Option<Box<Run>>,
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
    /// The open menu is the shortcut's overlay rather than a popup.
    overlay: bool,
    pub page: Page,
    config_handler: Option<cosmic_config::Config>,
    pub config: Config,
    pub menu_path: Option<PathBuf>,
    pub menu: Menu,
    /// Why the menu's file could not be read, while the last good menu stays.
    pub menu_error: Option<String>,
    pub warnings: Vec<String>,
    pub warnings_dismissed: bool,
    pub programs: Programs,
    /// The submenus opened as pages, by ID, outermost first.
    pub stack: Vec<String>,
    /// The inline submenus folded open, by ID.
    pub unfolded: BTreeSet<String>,
    pub running: BTreeMap<String, Running>,
    pub notes: BTreeMap<String, Note>,
    runs: u64,
    /// The item that waits for the user to confirm it.
    pub ask: Option<String>,
    /// Toggles' states, by ID, as their checks or the user last left them.
    pub toggles: BTreeMap<String, bool>,
    /// The output of live labels, by ID.
    pub labels: BTreeMap<String, String>,
    pub panel_label: Option<String>,
    probing: BTreeSet<String>,
    probes: Arc<Semaphore>,
    pub history: VecDeque<Run>,
    /// Where the runs are kept, and the toggles' states; none for pictures and tests.
    pub history_path: Option<PathBuf>,
    pub toggles_path: Option<PathBuf>,
    /// The run whose output the Output page shows.
    pub output: Option<Box<Run>>,
    /// A command failed while the menu was closed.
    pub failed_unseen: bool,
    /// What was typed to find an item.
    pub query: String,
    /// The row the keyboard is on.
    pub highlight: Option<usize>,
    pub upgrade: Upgrade,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("popup", &self.popup)
            .field("page", &self.page)
            .field("running", &self.running)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    /// Opens the popup under the panel's button, or where the panel puts popups.
    OpenPopup(Option<Rectangle<i32>>),
    /// Opens the popup, or closes it when it is open.
    TogglePopup,
    /// Opens the menu in front of everything with the keyboard on it, or closes it, as the
    /// global shortcut asks: a popup only gets the keyboard from a click on the panel.
    Shortcut,
    /// A click on the menu itself, which the overlay around it must not take for one outside.
    Ignore,
    Config(Config),
    MenuChanged,
    /// The user picked the item with this ID.
    Activate(String),
    Confirm,
    CancelAsk,
    Done(String, u64, Box<Run>),
    Cancel(String),
    Dismiss(String),
    ShowOutput(Box<Run>),
    Page(Page),
    Back,
    Switch(String, bool),
    Switched(String, bool, Box<Run>),
    Checked(String, bool),
    Labelled(String, Option<String>),
    PanelLabelled(Option<String>),
    /// Runs the checks and live labels that run this often, in seconds.
    Probe(u64),
    PanelProbe,
    Key(Key, keyboard::Modifiers, Option<String>),
    Copy(String),
    RunInTerminal(String),
    EditMenu,
    OpenMenuFile,
    DismissWarnings,
    ClearHistory,
    OpenUrl(String),
    SetPanelColors(bool),
    SetNotifySuccess(bool),
    SetTerminal(String),
    SetPanelText(String),
    SetPanelCommand(String),
    SetPanelIcon(String),
    SetShell(String),
    SetCheckUpdates(bool),
    Tick,
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

/// A row of the popup that the keyboard can go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// The submenus on the way, for an item found by typing.
    pub trail: Option<String>,
}

/// Whether a run that ended like this is notified.
pub fn wants_notice(notify: Notify, ok: bool, notify_success: bool) -> bool {
    match notify {
        Notify::Never => false,
        Notify::Always => true,
        Notify::Error => !ok || notify_success,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// A run that never started, for what went wrong before it could.
fn not_started(item: &Item, reason: String) -> Run {
    Run {
        item_id: item.id.clone(),
        label: item.label.clone(),
        started_ms: now_ms(),
        duration_ms: 0,
        outcome: Outcome::NotStarted(reason),
        stdout: String::new(),
        stderr: String::new(),
    }
}

/// What a check or a live label runs.
#[derive(Debug, Clone)]
enum Probe {
    Check(String),
    Label(String),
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

    pub fn runner(&self) -> Runner {
        Runner::new(&self.config.shell, self.programs.clone())
    }

    /// Reads the menu's file again. A file that does not read leaves the last good menu.
    pub fn reload(&mut self) {
        self.menu_path = self.config.menu_path();
        let Some(path) = self.menu_path.clone() else {
            self.menu_error = Some("There is no config folder for the menu.".to_owned());
            return;
        };
        match file::load_or_create(&path) {
            Ok(loaded) => self.set_menu(loaded.menu, loaded.warnings),
            Err(error) => {
                tracing::info!(%error, "cannot read the menu");
                self.menu_error = Some(error.to_string());
            }
        }
    }

    /// Shows `menu`, and forgets what was known of items it no longer has.
    pub fn set_menu(&mut self, menu: Menu, warnings: Vec<String>) {
        let same = menu == self.menu;
        self.menu = menu;
        self.menu_error = None;
        if warnings != self.warnings {
            self.warnings_dismissed = false;
        }
        self.warnings = warnings;
        let ids: BTreeSet<String> = self
            .menu
            .walk()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        self.notes.retain(|id, _| ids.contains(id));
        self.labels.retain(|id, _| ids.contains(id));
        self.toggles.retain(|id, _| ids.contains(id));
        self.unfolded.retain(|id| ids.contains(id));
        if self.ask.as_ref().is_some_and(|id| !ids.contains(id)) {
            self.ask = None;
        }
        if let Some(path) = &self.toggles_path {
            for (id, on) in toggles::load(path) {
                if self.is_remembered(&id) {
                    self.toggles.insert(id, on);
                }
            }
        }
        self.trim_stack();
        if !same {
            self.highlight = None;
        }
    }

    /// Whether the item is a toggle without a check, whose state is the one last switched to.
    fn is_remembered(&self, id: &str) -> bool {
        matches!(
            self.menu.find(id).map(|item| &item.kind),
            Some(Kind::Toggle(toggle)) if toggle.state == ToggleState::Remember
        )
    }

    /// Leaves the pages of submenus that are gone.
    fn trim_stack(&mut self) {
        let mut items: &[Item] = &self.menu.items;
        let mut kept = 0;
        for id in &self.stack {
            match items
                .iter()
                .find(|item| &item.id == id)
                .and_then(Item::children)
            {
                Some(children) => {
                    items = children;
                    kept += 1;
                }
                None => break,
            }
        }
        self.stack.truncate(kept);
    }

    /// The items of the submenu shown as a page, or of the menu.
    pub fn level(&self) -> &[Item] {
        let mut items: &[Item] = &self.menu.items;
        for id in &self.stack {
            if let Some(children) = items
                .iter()
                .find(|item| &item.id == id)
                .and_then(Item::children)
            {
                items = children;
            }
        }
        items
    }

    /// The submenu shown as a page.
    pub fn submenu(&self) -> Option<&Item> {
        self.stack.last().and_then(|id| self.menu.find(id))
    }

    pub fn hits(&self) -> Vec<Hit> {
        filter::find(&self.menu.items, &self.query)
    }

    /// The rows the keyboard goes through, in the order they show.
    pub fn rows(&self) -> Vec<Row> {
        fn walk(app: &App, items: &[Item], out: &mut Vec<Row>) {
            for item in items {
                if item.hidden || item.is_separator() {
                    continue;
                }
                out.push(Row {
                    id: item.id.clone(),
                    trail: None,
                });
                if let Kind::Submenu {
                    items,
                    inline: true,
                } = &item.kind
                    && app.unfolded.contains(&item.id)
                {
                    walk(app, items, out);
                }
            }
        }
        if !self.query.is_empty() {
            return self
                .hits()
                .into_iter()
                .filter_map(|hit| {
                    let item = tree::get(&self.menu.items, &hit.path)?;
                    Some(Row {
                        id: item.id.clone(),
                        trail: Some(hit.breadcrumb()),
                    })
                })
                .collect();
        }
        let mut out = Vec::new();
        walk(self, self.level(), &mut out);
        out
    }

    pub fn is_highlighted(&self, id: &str) -> bool {
        self.highlight
            .and_then(|index| self.rows().into_iter().nth(index))
            .is_some_and(|row| row.id == id)
    }

    /// The edge of the screen the panel is on.
    pub fn panel_anchor(&self) -> cosmic::applet::cosmic_panel_config::PanelAnchor {
        self.core.applet.anchor
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    pub fn toggle_state(&self, id: &str) -> bool {
        self.toggles.get(id).copied().unwrap_or(false)
    }

    /// The label an item shows: its live label's output, else its own.
    pub fn label<'a>(&'a self, item: &'a Item) -> &'a str {
        self.labels
            .get(&item.id)
            .map_or(item.label.as_str(), String::as_str)
    }

    pub fn look(&self) -> Look {
        if self.failed_unseen {
            Look::Failed
        } else if self.running.is_empty() {
            Look::Idle
        } else {
            Look::Running
        }
    }

    /// The text beside the panel's icon.
    pub fn panel_text(&self) -> Option<String> {
        if !self.config.panel_command.trim().is_empty() {
            return self.panel_label.clone();
        }
        let text = self.config.panel_text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    pub fn tooltip(&self) -> String {
        let mut lines = vec![NAME.to_owned()];
        match self.running.len() {
            0 => {}
            1 => lines.push("1 command runs".to_owned()),
            n => lines.push(format!("{n} commands run")),
        }
        if let Some(run) = self.history.front().filter(|run| !run.outcome.is_ok()) {
            lines.push(format!("{} failed: {}", run.label, run.summary()));
        }
        if self.menu_error.is_some() {
            lines.push("The menu's file has a mistake.".to_owned());
        }
        lines.join("\n")
    }

    fn note(&mut self, id: &str, text: impl Into<String>, problem: bool) {
        self.notes.insert(
            id.to_owned(),
            Note {
                text: text.into(),
                problem,
                run: None,
            },
        );
    }

    fn record(&mut self, run: &Run) {
        if let Some(path) = &self.history_path
            && let Err(error) = history::append(path, run)
        {
            tracing::debug!(%error, "cannot keep the run in the history");
        }
        self.history.push_front(run.clone());
        self.history.truncate(history::KEPT);
    }

    fn load_history(&mut self) {
        if let Some(path) = &self.history_path {
            self.history = history::load(path);
        }
    }

    /// Does what the item is for.
    fn activate(&mut self, id: &str, confirmed: bool) -> Task<Message> {
        let Some(item) = self.menu.find(id).cloned() else {
            return Task::none();
        };
        self.ask = None;
        match &item.kind {
            Kind::Separator => Task::none(),
            Kind::Submenu { inline: true, .. } if self.query.is_empty() => {
                if !self.unfolded.remove(&item.id) {
                    self.unfolded.insert(item.id.clone());
                }
                Task::none()
            }
            Kind::Submenu { .. } => {
                self.stack = tree::find(&self.menu.items, &item.id)
                    .map(|path| {
                        (1..=path.len())
                            .filter_map(|n| tree::get(&self.menu.items, &path[..n]))
                            .map(|item| item.id.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                self.query.clear();
                self.highlight = None;
                Task::none()
            }
            Kind::Toggle(_) => {
                let on = !self.toggle_state(&item.id);
                self.switch(&item, on)
            }
            Kind::Open(Open::Copy(text)) => {
                self.note(&item.id, "Copied.", false);
                cosmic::iced::clipboard::write(text.clone())
            }
            Kind::Open(target) => match cosmic_command_runner::open::open(target) {
                Ok(()) => self.close_popup(),
                Err(problem) => {
                    self.note(&item.id, problem, true);
                    Task::none()
                }
            },
            Kind::Command(command) => {
                if command.confirm && !confirmed {
                    self.ask = Some(item.id.clone());
                    return Task::none();
                }
                if command.terminal {
                    self.run_in_terminal(&item)
                } else {
                    self.run(&item)
                }
            }
        }
    }

    fn run_in_terminal(&mut self, item: &Item) -> Task<Message> {
        let Kind::Command(command) = &item.kind else {
            return Task::none();
        };
        let env: Vec<(String, String)> = command
            .env
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let started = terminal::command(
            &self.programs,
            &self.config.terminal,
            &self.runner().shell_for(command.shell.as_deref()),
            &command.run,
            command.hold,
            command.cwd.as_deref(),
            &env,
        )
        .and_then(|terminal| terminal.spawn());
        match started {
            Ok(()) => {
                let mut run = not_started(item, String::new());
                run.outcome = Outcome::Handed;
                self.record(&run);
                self.notes.remove(&item.id);
                self.close_popup()
            }
            Err(problem) => {
                let run = not_started(item, problem);
                self.record(&run);
                self.ended(&run, command.notify, command.outcome);
                Task::none()
            }
        }
    }

    fn run(&mut self, item: &Item) -> Task<Message> {
        let Kind::Command(command) = &item.kind else {
            return Task::none();
        };
        if let Some(running) = self.running.remove(&item.id)
            && let Some(cancel) = running.cancel
        {
            // A new run takes the place of the one before.
            let _ = cancel.send(());
        }
        self.runs += 1;
        let run = self.runs;
        let (cancel, cancelled) = oneshot::channel();
        self.running.insert(
            item.id.clone(),
            Running {
                run,
                started: Instant::now(),
                cancel: Some(cancel),
            },
        );
        self.notes.remove(&item.id);
        let job = Job {
            item_id: item.id.clone(),
            label: item.label.clone(),
            run: command.run.clone(),
            cwd: command.cwd.clone(),
            shell: command.shell.clone(),
            env: command
                .env
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            timeout: command.timeout.map(Duration::from_secs),
        };
        let runner = self.runner();
        let id = item.id.clone();
        cosmic::task::future(async move {
            let result = runner.run(job, Some(cancelled)).await;
            Message::Done(id, run, Box::new(result))
        })
    }

    fn done(&mut self, id: &str, run: u64, result: &Run) {
        let current = self
            .running
            .get(id)
            .is_some_and(|running| running.run == run);
        if current {
            self.running.remove(id);
        }
        self.record(result);
        // A run that a newer one took the place of tells nothing more.
        if !current && result.outcome == Outcome::Cancelled {
            return;
        }
        let (notify, outcome) = match self.menu.find(id).map(|item| &item.kind) {
            Some(Kind::Command(command)) => (command.notify, command.outcome),
            _ => (Notify::Error, ShowOutcome::default()),
        };
        self.ended(result, notify, outcome);
    }

    /// Tells how a run went: in the popup when it is open, else by a notification too.
    fn ended(&mut self, run: &Run, notify_policy: Notify, outcome: ShowOutcome) {
        let ok = run.outcome.is_ok();
        let cancelled_here = run.outcome == Outcome::Cancelled && self.is_open();
        let shown = outcome.shows(ok) && !cancelled_here;
        if !shown {
            self.notes.remove(&run.item_id);
        }
        if cancelled_here {
            return;
        }
        if shown {
            self.notes.insert(
                run.item_id.clone(),
                Note {
                    text: run.summary(),
                    problem: !ok,
                    run: run.has_output().then(|| Box::new(run.clone())),
                },
            );
        }
        if self.is_open() {
            return;
        }
        if !ok && shown {
            self.failed_unseen = true;
        }
        if wants_notice(notify_policy, ok, self.config.notify_success) {
            let summary = if ok {
                format!("{} is done", run.label)
            } else {
                format!("{} failed", run.label)
            };
            let mut body = run.summary();
            if let Some(line) = run.last_line() {
                body = format!("{body}\n{line}");
            }
            notify(&summary, &body);
        }
    }

    fn switch(&mut self, item: &Item, on: bool) -> Task<Message> {
        let Kind::Toggle(toggle) = &item.kind else {
            return Task::none();
        };
        if self.running.contains_key(&item.id) {
            return Task::none();
        }
        self.runs += 1;
        let run = self.runs;
        self.running.insert(
            item.id.clone(),
            Running {
                run,
                started: Instant::now(),
                cancel: None,
            },
        );
        self.notes.remove(&item.id);
        // The switch shows the new state while the command runs.
        self.toggles.insert(item.id.clone(), on);
        let command = if on { &toggle.on } else { &toggle.off };
        let job = Job {
            timeout: Some(SWITCH_TIMEOUT),
            ..Job::new(&item.id, &item.label, command)
        };
        let runner = self.runner();
        let id = item.id.clone();
        cosmic::task::future(async move {
            let result = runner.run(job, None).await;
            Message::Switched(id, on, Box::new(result))
        })
    }

    fn switched(&mut self, id: &str, on: bool, result: &Run) -> Task<Message> {
        self.running.remove(id);
        self.record(result);
        let Some(item) = self.menu.find(id).cloned() else {
            return Task::none();
        };
        if !result.outcome.is_ok() {
            self.toggles.insert(id.to_owned(), !on);
            self.ended(result, Notify::Error, ShowOutcome::default());
            return Task::none();
        }
        match &item.kind {
            Kind::Toggle(toggle) => match &toggle.state {
                ToggleState::Remember => {
                    self.remember();
                    Task::none()
                }
                ToggleState::Check { command, .. } => {
                    self.probe_one(id, Probe::Check(command.clone()))
                }
            },
            _ => Task::none(),
        }
    }

    /// Keeps the states of the toggles without a check.
    fn remember(&self) {
        let Some(path) = &self.toggles_path else {
            return;
        };
        let remembered: BTreeMap<String, bool> = self
            .toggles
            .iter()
            .filter(|(id, _)| self.is_remembered(id))
            .map(|(id, on)| (id.clone(), *on))
            .collect();
        if let Err(error) = toggles::save(path, &remembered) {
            tracing::debug!(%error, "cannot keep the toggles' states");
        }
    }

    fn probe_one(&mut self, id: &str, probe: Probe) -> Task<Message> {
        if !self.probing.insert(id.to_owned()) {
            return Task::none();
        }
        let runner = self.runner();
        let permits = self.probes.clone();
        let id = id.to_owned();
        let timeout = Duration::from_secs(CHECK_TIMEOUT);
        cosmic::task::future(async move {
            let _permit = permits.acquire().await;
            match probe {
                Probe::Check(command) => {
                    let on = runner.check(&id, &command, timeout).await;
                    Message::Checked(id, on)
                }
                Probe::Label(command) => {
                    let line = runner.line(&id, &command, timeout).await;
                    Message::Labelled(id, line)
                }
            }
        })
    }

    /// Runs the checks and live labels that run every `every` seconds, or all of them.
    fn probe(&mut self, every: Option<u64>) -> Task<Message> {
        let mut probes = Vec::new();
        for item in self.menu.walk() {
            if item.hidden {
                continue;
            }
            if let Kind::Toggle(toggle) = &item.kind
                && let ToggleState::Check {
                    command,
                    every: interval,
                } = &toggle.state
                && every.is_none_or(|every| every == *interval)
            {
                probes.push((item.id.clone(), Probe::Check(command.clone())));
            }
            if let Some(live) = &item.live
                && every.is_none_or(|every| every == live.every)
            {
                probes.push((item.id.clone(), Probe::Label(live.command.clone())));
            }
        }
        let tasks: Vec<Task<Message>> = probes
            .into_iter()
            .map(|(id, probe)| self.probe_one(&id, probe))
            .collect();
        Task::batch(tasks)
    }

    fn probe_panel(&self) -> Task<Message> {
        let command = self.config.panel_command.trim().to_owned();
        if command.is_empty() {
            return Task::none();
        }
        let runner = self.runner();
        cosmic::task::future(async move {
            let line = runner
                .line("panel", &command, Duration::from_secs(CHECK_TIMEOUT))
                .await;
            Message::PanelLabelled(line)
        })
    }

    /// The intervals of the checks and live labels, in seconds.
    fn intervals(&self) -> BTreeSet<u64> {
        let mut intervals = BTreeSet::new();
        for item in self.menu.walk() {
            if let Kind::Toggle(toggle) = &item.kind
                && let ToggleState::Check { every, .. } = toggle.state
            {
                intervals.insert(every);
            }
            if let Some(live) = &item.live {
                intervals.insert(live.every);
            }
        }
        intervals
    }

    fn back(&mut self) {
        self.ask = None;
        self.highlight = None;
        match self.page {
            Page::Output => {
                self.page = Page::History;
                self.output = None;
            }
            Page::Settings | Page::History => self.page = Page::Main,
            Page::Main => {
                self.stack.pop();
            }
        }
    }

    fn close_popup(&mut self) -> Task<Message> {
        match self.popup {
            Some(id) if self.overlay => {
                // The overlay is gone once destroyed; nothing says so afterwards.
                self.popup_closed();
                cosmic::task::message(Message::Surface(destroy_layer_shell(id)))
            }
            Some(id) => cosmic::task::message(Message::Surface(destroy_popup(id))),
            None => Task::none(),
        }
    }

    fn popup_closed(&mut self) {
        self.popup = None;
        self.overlay = false;
        self.page = Page::Main;
        self.stack.clear();
        self.ask = None;
        self.query.clear();
        self.highlight = None;
        self.output = None;
        // What came of the runs stays for the next time, unless it was fine.
        self.notes.retain(|_, note| note.problem);
    }

    /// The popup has opened: what the menu shows is looked at again.
    fn popup_opened(&mut self) {
        self.failed_unseen = false;
        self.programs = Programs::current();
        self.load_history();
    }

    /// The row the keyboard goes to from `at`, down or up, round at the ends.
    fn moved(at: Option<usize>, count: usize, down: bool) -> Option<usize> {
        if count == 0 {
            return None;
        }
        Some(match (at, down) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => at.checked_sub(1).unwrap_or(count - 1),
        })
    }

    fn key(
        &mut self,
        key: &Key,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
    ) -> Task<Message> {
        // Before the modifiers: right after the shortcut, the keys it was made of can still
        // count as held.
        if let Key::Named(Named::Escape) = key {
            return self.escape();
        }
        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            return Task::none();
        }
        if self.page != Page::Main {
            if matches!(key, Key::Named(Named::Backspace | Named::ArrowLeft)) {
                self.back();
            }
            return Task::none();
        }
        let rows = self.rows();
        match key {
            Key::Named(Named::ArrowDown) => {
                self.highlight = Self::moved(self.highlight, rows.len(), true);
            }
            Key::Named(Named::ArrowUp) => {
                self.highlight = Self::moved(self.highlight, rows.len(), false);
            }
            Key::Named(Named::Tab) => {
                self.highlight = Self::moved(self.highlight, rows.len(), !modifiers.shift());
            }
            Key::Named(Named::Home) if !rows.is_empty() => self.highlight = Some(0),
            Key::Named(Named::End) if !rows.is_empty() => self.highlight = Some(rows.len() - 1),
            Key::Named(Named::Enter | Named::ArrowRight) => return self.enter(key, &rows),
            // Space picks the row, unless it is part of what is typed.
            Key::Character(c) if c.as_str() == " " && self.query.is_empty() => {
                return self.enter(key, &rows);
            }
            Key::Named(Named::Backspace) => {
                if self.query.pop().is_some() {
                    self.highlight = (!self.query.is_empty()).then_some(0);
                } else {
                    self.back();
                }
            }
            Key::Named(Named::ArrowLeft) if self.query.is_empty() => self.back(),
            _ => return self.typed(text, &rows),
        }
        Task::none()
    }

    fn escape(&mut self) -> Task<Message> {
        if !self.query.is_empty() {
            self.query.clear();
            self.highlight = None;
        } else if self.ask.is_some() {
            self.ask = None;
        } else if self.page == Page::Main && self.stack.is_empty() {
            return self.close_popup();
        } else {
            self.back();
        }
        Task::none()
    }

    /// Enter, Space or Right on the highlighted row, or on the only one found.
    fn enter(&mut self, key: &Key, rows: &[Row]) -> Task<Message> {
        if matches!(key, Key::Named(Named::Enter))
            && let Some(id) = self.ask.take()
        {
            return self.activate(&id, true);
        }
        let index = self.highlight.or((rows.len() == 1).then_some(0));
        let Some(row) = index.and_then(|index| rows.get(index)) else {
            return Task::none();
        };
        let is_submenu = self
            .menu
            .find(&row.id)
            .is_some_and(|item| item.children().is_some());
        if matches!(key, Key::Named(Named::ArrowRight)) && !is_submenu {
            return Task::none();
        }
        let id = row.id.clone();
        let task = self.activate(&id, false);
        if is_submenu && !self.unfolded.contains(&id) {
            self.highlight = Some(0);
        }
        task
    }

    /// A key that writes text: a digit runs that row, anything else finds items.
    fn typed(&mut self, text: Option<&str>, rows: &[Row]) -> Task<Message> {
        let Some(text) =
            text.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
        else {
            return Task::none();
        };
        if self.query.is_empty()
            && let Ok(n) = text.parse::<usize>()
            && (1..=9).contains(&n)
        {
            return match rows.get(n - 1) {
                Some(row) => {
                    let id = row.id.clone();
                    self.activate(&id, false)
                }
                None => Task::none(),
            };
        }
        if text.trim().is_empty() && self.query.is_empty() {
            return Task::none();
        }
        self.query.push_str(text);
        self.highlight = Some(0);
        Task::none()
    }

    fn edit_menu(&mut self) -> Task<Message> {
        let program = std::env::current_exe().map_or_else(
            |_| env!("CARGO_PKG_NAME").to_owned(),
            |path| path.to_string_lossy().into_owned(),
        );
        let mut command = cosmic_applet_terminal::Command::new(vec![program, "--edit".into()]);
        if let Some(path) = &self.menu_path {
            command.argv.push(path.to_string_lossy().into_owned());
        }
        match command.spawn() {
            Ok(()) => self.close_popup(),
            Err(problem) => {
                self.menu_error = Some(problem);
                Task::none()
            }
        }
    }

    fn open_menu_file(&mut self) -> Task<Message> {
        let Some(path) = self.menu_path.clone() else {
            return Task::none();
        };
        if !path.exists()
            && let Err(error) = file::save(&path, &self.menu)
        {
            self.menu_error = Some(error.to_string());
            return Task::none();
        }
        // In the text editor: browsers claim TOML and would download it.
        if let Err(error) = cosmic_command_runner::open::open_text(&path, "application/toml") {
            self.menu_error = Some(error);
            return Task::none();
        }
        self.close_popup()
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
                        &format!("Commands applet {version} is available"),
                        "Open the Commands applet to update.",
                    );
                    self.save(|config, handler| config.set_notified_version(handler, version));
                }
                self.upgrade.available = Some(release);
            }
            Ok(None) => self.upgrade.available = None,
            Err(error) => tracing::info!(%error, "cannot look for a new release"),
        }
    }

    /// An applet with these settings, an empty menu and no config handler, for pictures and
    /// tests.
    pub fn with_config(core: Core, config: Config) -> Self {
        Self {
            core,
            popup: None,
            overlay: false,
            page: Page::Main,
            config_handler: None,
            config,
            menu_path: None,
            menu: Menu::default(),
            menu_error: None,
            warnings: Vec::new(),
            warnings_dismissed: false,
            programs: Programs::default(),
            stack: Vec::new(),
            unfolded: BTreeSet::new(),
            running: BTreeMap::new(),
            notes: BTreeMap::new(),
            runs: 0,
            ask: None,
            toggles: BTreeMap::new(),
            labels: BTreeMap::new(),
            panel_label: None,
            probing: BTreeSet::new(),
            probes: Arc::new(Semaphore::new(PROBES_AT_ONCE)),
            history: VecDeque::new(),
            history_path: None,
            toggles_path: None,
            output: None,
            failed_unseen: false,
            query: String::new(),
            highlight: None,
            upgrade: Upgrade {
                kind: InstallKind::Other,
                available: None,
                installing: false,
                error: None,
            },
        }
    }

    /// Marks a command as running, for pictures and tests.
    pub fn show_running(&mut self, id: &str) {
        self.running.insert(
            id.to_owned(),
            Running {
                run: 0,
                started: Instant::now(),
                cancel: None,
            },
        );
    }

    /// Shows what came of a run, for pictures and tests.
    pub fn show_note(&mut self, run: &Run) {
        self.notes.insert(
            run.item_id.clone(),
            Note {
                text: run.summary(),
                problem: !run.outcome.is_ok(),
                run: run.has_output().then(|| Box::new(run.clone())),
            },
        );
    }

    /// The popup's surface, opened under the panel's button at `anchor`, or where the panel
    /// puts applets' popups.
    fn open_popup(anchor: Option<Rectangle<i32>>) -> Message {
        Message::Surface(app_popup::<App>(
            |_| cosmic::surface::action::LiveSettings::default(),
            move |state: &mut App| {
                let id = Id::unique();
                state.popup = Some(id);
                state.popup_opened();
                let mut settings = state.core.applet.get_popup_settings(
                    state.core.main_window_id().unwrap_or(Id::NONE),
                    id,
                    None,
                    None,
                    None,
                );
                if let Some(anchor) = anchor {
                    settings.positioner.anchor_rect = anchor;
                }
                settings
            },
            Some(Box::new(|state: &App| {
                Element::from(state.core.applet.popup_container(view::popup(state)))
                    .map(cosmic::Action::App)
            })),
        ))
    }
}

impl App {
    /// The shortcut's menu: a see-through layer over the active screen that takes the keyboard,
    /// with the menu by the panel. A click beside the menu closes it.
    fn open_overlay() -> Message {
        use cosmic::cctk::sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
        use cosmic::iced::platform_specific::runtime::wayland::layer_surface::{
            IcedOutput, SctkLayerSurfaceSettings,
        };
        Message::Surface(app_layer_shell::<App>(
            |_| cosmic::surface::action::LiveSettings::default(),
            |state: &mut App| {
                let id = Id::unique();
                state.popup = Some(id);
                state.overlay = true;
                state.popup_opened();
                SctkLayerSurfaceSettings {
                    id,
                    layer: Layer::Overlay,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                    output: IcedOutput::Active,
                    namespace: "cosmic-command-applet".to_owned(),
                    size: Some((None, None)),
                    // Clear of the panel, so the menu sits beside it.
                    exclusive_zone: 0,
                    size_limits: cosmic::iced::Limits::NONE.min_width(1.0).min_height(1.0),
                    ..SctkLayerSurfaceSettings::default()
                }
            },
            Some(Box::new(|state: &App| {
                view::overlay(state).map(cosmic::Action::App)
            })),
        ))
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
        app.history_path = history::default_path();
        app.toggles_path = toggles::default_path();
        app.programs = Programs::current();
        let running = std::env::current_exe().ok();
        app.upgrade.kind = APPLET.install_kind(running.as_deref());
        app.reload();
        app.load_history();
        let mut tasks = vec![app.probe_panel()];
        if app.update_due() {
            tasks.push(cosmic::task::message(Message::CheckUpdate));
        }
        (app, Task::batch(tasks))
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup_closed();
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::TogglePopup => {
                if self.popup.is_some() {
                    return self.close_popup();
                }
                return cosmic::task::message(Message::OpenPopup(None));
            }
            Message::Shortcut => {
                if self.popup.is_some() {
                    return self.close_popup();
                }
                return Task::batch([
                    cosmic::task::message(Self::open_overlay()),
                    self.probe(None),
                ]);
            }
            Message::Ignore => {}
            Message::OpenPopup(anchor) => {
                if self.popup.is_some() {
                    return Task::none();
                }
                return Task::batch([
                    cosmic::task::message(Self::open_popup(anchor)),
                    self.probe(None),
                ]);
            }
            Message::Config(config) => {
                let panel_changed = config.panel_command != self.config.panel_command;
                let menu_changed = config.menu_file != self.config.menu_file;
                self.config = config;
                if menu_changed {
                    self.reload();
                }
                if panel_changed {
                    self.panel_label = None;
                    return self.probe_panel();
                }
            }
            Message::MenuChanged => {
                self.reload();
                if self.is_open() {
                    return self.probe(None);
                }
            }
            Message::Activate(id) => return self.activate(&id, false),
            Message::Confirm => {
                if let Some(id) = self.ask.take() {
                    return self.activate(&id, true);
                }
            }
            Message::CancelAsk => self.ask = None,
            Message::Done(id, run, result) => self.done(&id, run, &result),
            Message::Cancel(id) => {
                if let Some(cancel) = self
                    .running
                    .get_mut(&id)
                    .and_then(|running| running.cancel.take())
                {
                    let _ = cancel.send(());
                }
            }
            Message::Dismiss(id) => {
                self.notes.remove(&id);
            }
            Message::ShowOutput(run) => {
                self.output = Some(run);
                self.page = Page::Output;
            }
            Message::Page(page) => {
                if page == Page::History {
                    self.load_history();
                }
                if page == Page::Main {
                    self.stack.clear();
                }
                self.page = page;
                self.highlight = None;
            }
            Message::Back => self.back(),
            Message::Switch(id, on) => {
                if let Some(item) = self.menu.find(&id).cloned() {
                    return self.switch(&item, on);
                }
            }
            Message::Switched(id, on, result) => return self.switched(&id, on, &result),
            Message::Checked(id, on) => {
                self.probing.remove(&id);
                // A switch that runs knows better than a check that started before it.
                if !self.running.contains_key(&id) {
                    self.toggles.insert(id, on);
                }
            }
            Message::Labelled(id, line) => {
                self.probing.remove(&id);
                match line {
                    Some(line) => self.labels.insert(id, line),
                    None => self.labels.remove(&id),
                };
            }
            Message::PanelLabelled(line) => self.panel_label = line,
            Message::Probe(every) => {
                if self.is_open() {
                    return self.probe(Some(every));
                }
            }
            Message::PanelProbe => return self.probe_panel(),
            Message::Key(key, modifiers, text) => {
                if self.is_open() {
                    return self.key(&key, modifiers, text.as_deref());
                }
            }
            Message::Copy(text) => return cosmic::iced::clipboard::write(text),
            Message::RunInTerminal(id) => {
                if let Some(item) = self.menu.find(&id).cloned() {
                    return self.run_in_terminal(&item);
                }
            }
            Message::EditMenu => return self.edit_menu(),
            Message::OpenMenuFile => return self.open_menu_file(),
            Message::DismissWarnings => self.warnings_dismissed = true,
            Message::ClearHistory => {
                if let Some(path) = &self.history_path
                    && let Err(error) = history::clear(path)
                {
                    tracing::warn!(%error, "cannot clear the history");
                }
                self.history.clear();
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::SetPanelColors(colored) => {
                self.save(|config, handler| config.set_panel_colors(handler, colored));
            }
            Message::SetNotifySuccess(on) => {
                self.save(|config, handler| config.set_notify_success(handler, on));
            }
            Message::SetTerminal(terminal) => {
                self.save(|config, handler| config.set_terminal(handler, terminal));
            }
            Message::SetPanelText(text) => {
                self.save(|config, handler| config.set_panel_text(handler, text));
            }
            Message::SetPanelCommand(command) => {
                self.save(|config, handler| config.set_panel_command(handler, command));
            }
            Message::SetPanelIcon(icon) => {
                self.save(|config, handler| config.set_panel_icon(handler, icon));
            }
            Message::SetShell(shell) => {
                self.save(|config, handler| config.set_shell(handler, shell));
            }
            Message::SetCheckUpdates(check) => {
                self.save(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.upgrade.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::Tick => {
                if self.update_due() {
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
            // `cosmic-command-applet --open`, from a keyboard shortcut.
            ipc::subscription().map(|()| Message::Shortcut),
        ];
        if let Some(path) = &self.menu_path {
            subscriptions
                .push(menu_watch::subscription(path.clone()).map(|()| Message::MenuChanged));
        }
        if !self.config.panel_command.trim().is_empty() {
            let every = Duration::from_secs(self.config.panel_every.max(1));
            subscriptions.push(cosmic::iced::time::every(every).map(|_| Message::PanelProbe));
        }
        if self.is_open() {
            subscriptions.push(cosmic::iced::event::listen_with(|event, status, _| match (
                event, status,
            ) {
                (
                    cosmic::iced::Event::Keyboard(keyboard::Event::KeyPressed {
                        key,
                        modifiers,
                        text,
                        ..
                    }),
                    cosmic::iced::event::Status::Ignored,
                ) => Some(Message::Key(
                    key,
                    modifiers,
                    text.map(|text| text.to_string()),
                )),
                _ => None,
            }));
            for every in self.intervals() {
                subscriptions.push(
                    cosmic::iced::time::every(Duration::from_secs(every))
                        .with(every)
                        .map(|(every, _)| Message::Probe(every)),
                );
            }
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
        let button = view::panel::button(
            self.look(),
            self.panel_text(),
            self.config.panel_colors,
            &self.config.panel_icon,
            &self.core.applet,
        )
        .on_press_with_rectangle(move |offset, bounds| {
            if open.is_some() {
                return Message::TogglePopup;
            }
            Message::OpenPopup(Some(rect(offset, bounds)))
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
