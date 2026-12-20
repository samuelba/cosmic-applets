//! The applet: its state, what each message does, and the panel button.

use std::collections::{BTreeMap, HashMap, HashSet};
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
use cosmic_syncthing_client::Server;
use cosmic_syncthing_client::discover::{self, Local};
use cosmic_syncthing_client::service::{Command, Service, UnitState};
use cosmic_syncthing_core::{Error, Link, Status, Update as ServerUpdate, format, overall};
use semver::Version;

use crate::config::{self, Config, PanelExtra, PanelMode, ServerConfig};
use crate::desktop::{notify, open_path, open_url};
use crate::forms::{Field, ServerForm, Typed};
use crate::notices::notices;
use crate::servers::{self, Runtime};
use crate::{keys, view};

pub const APP_ID: &str = "dev.samuelba.CosmicSyncthingApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-syncthing-applet";
/// How often to see whether the six-hourly look for an update is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);
/// How often the local service's state is read while the popup is open.
const UNIT_TICK: Duration = Duration::from_secs(5);

/// The parts that fold open, by server ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fold {
    Server(String),
    Folders(String),
    Devices(String),
    Recent(String),
    /// A folder's errors, by server and folder ID.
    Errors(String, String),
}

/// What an action works on. A new action on it takes the place of the last one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Folder(String, String),
    Device(String, String),
    Server(String),
    Service,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
    /// The form in [`App::form`].
    Server,
    /// Which folders of a server to list.
    Folders(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notify {
    Errors,
    Pending,
    Finished,
    Offline,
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
    /// The enabled servers, by ID.
    pub runtimes: BTreeMap<String, Runtime>,
    local: Option<Local>,
    keys: HashMap<String, String>,
    keys_loaded: bool,
    /// Whether the popup is open, for the servers to read traffic often.
    looking: Arc<AtomicBool>,
    /// The folds that are not as they start.
    pub toggled: HashSet<Fold>,
    /// The run of the action going on, by what it works on.
    pub busy: BTreeMap<Target, u64>,
    /// Why the last action on each did not work, until dismissed.
    pub notices: BTreeMap<Target, String>,
    runs: u64,
    pub unit: UnitState,
    pub form: Option<ServerForm>,
    pub upgrade: Upgrade,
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
    Server(String, Box<ServerUpdate>),
    Keys(keys::Keys),
    /// The key of a server is in the keyring, or not, and the server can be saved.
    KeySaved(ServerConfig, Result<(), String>),
    Tick,
    Toggle(Fold),
    Page(Page),
    PauseFolder(String, String, bool),
    Rescan(String, Option<String>),
    PauseDevice(String, String, bool),
    /// Pauses or resumes all devices of a server.
    PauseAll(String, bool),
    RunService(Command),
    Unit(UnitState),
    RefreshUnit,
    Done(Target, u64, Result<(), Error>),
    Dismiss(Target),
    OpenUrl(String),
    OpenPath(String),
    /// Opens the form for a server, or for a new one.
    EditServer(Option<String>),
    FormInput(Field, Typed),
    FormShowKey,
    FormSubmit,
    FormSaveAnyway,
    FormTrust,
    FormChecked(Result<String, Error>),
    FormRemove,
    FormCancel,
    DetectLocal,
    SetEnabled(String, bool),
    SetPanelMode(PanelMode),
    SetPanelExtra(PanelExtra),
    SetOnlyAttention(bool),
    SetPanelColors(bool),
    SetHidden(String, String, bool),
    SetNotify(Notify, bool),
    SetCheckUpdates(bool),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

/// The input that a form starts with.
pub fn first_input() -> widget::Id {
    widget::Id::new("first-input")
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

    /// Writes the servers even when they are already shown here, as a new one is before its key
    /// is kept: the applets of other panels only learn of them from the config.
    fn save_servers(&mut self, servers: Vec<ServerConfig>) {
        if let Some(handler) = &self.config_handler
            && let Err(error) = cosmic_config::ConfigSet::set(handler, "servers", &servers)
        {
            tracing::warn!(%error, "cannot save the servers");
        }
        self.config.servers = servers;
        self.renew();
    }

    /// The runtimes after the servers, their keys or the local config changed.
    fn renew(&mut self) {
        let mut runtimes = BTreeMap::new();
        for server in self.config.servers.iter().filter(|server| server.enabled) {
            let reach = servers::reach(
                server,
                self.local.as_ref(),
                self.keys.get(&server.id).map(String::as_str),
                self.keys_loaded,
            );
            let old = self.runtimes.get(&server.id).cloned().unwrap_or_default();
            runtimes.insert(server.id.clone(), old.renewed(reach, server.local));
        }
        self.runtimes = runtimes;
    }

    fn load_keys(&self) -> Task<Message> {
        let remote = self
            .config
            .servers
            .iter()
            .filter(|server| !server.local)
            .map(|server| server.id.clone())
            .collect();
        load_keys_of(remote)
    }

    /// The servers that need a key this applet does not have, such as one that the applet of
    /// another panel added.
    pub fn keys_missing(&self) -> Vec<String> {
        self.config
            .servers
            .iter()
            .filter(|server| server.enabled && !server.local && !self.keys.contains_key(&server.id))
            .map(|server| server.id.clone())
            .collect()
    }

    fn has_local(&self) -> bool {
        self.config.servers.iter().any(|server| server.local)
    }

    fn refresh_unit(&self) -> Task<Message> {
        if !self.has_local() {
            return Task::none();
        }
        cosmic::task::future(async { Message::Unit(Service::session().await.state().await) })
    }

    /// The folders hidden on a server.
    pub fn hidden(&self, server: &str) -> &[String] {
        self.config
            .server(server)
            .map_or(&[], |server| server.hidden_folders.as_slice())
    }

    pub fn is_open(&self, fold: &Fold) -> bool {
        let by_default = matches!(fold, Fold::Folders(_));
        by_default != self.toggled.contains(fold)
    }

    pub fn is_busy(&self, target: &Target) -> bool {
        self.busy.contains_key(target)
    }

    /// The enabled servers in the order the user added them, with their runtime.
    pub fn shown_servers(&self) -> Vec<(&ServerConfig, &Runtime)> {
        self.config
            .servers
            .iter()
            .filter_map(|server| Some((server, self.runtimes.get(&server.id)?)))
            .collect()
    }

    /// The panel's icons, and the text after them.
    pub fn panel(&self) -> (Vec<Status>, Option<String>) {
        let shown = self.shown_servers();
        let statuses: Vec<Status> = shown
            .iter()
            .map(|(server, runtime)| runtime.state.status(&server.hidden_folders))
            .collect();
        let worst = overall(statuses.iter().copied()).unwrap_or(Status::Unreachable);
        let icons = match self.config.panel_mode {
            PanelMode::PerServer if !statuses.is_empty() => statuses,
            _ => vec![worst],
        };
        let extra = match self.config.panel_extra {
            PanelExtra::Nothing => None,
            PanelExtra::Percent => shown
                .iter()
                .filter_map(|(server, runtime)| runtime.state.progress(&server.hidden_folders))
                .reduce(|a, b| a + b)
                .filter(|_| worst == Status::Syncing)
                .map(|progress| format!("{} %", progress.percent())),
            PanelExtra::Rate => {
                let (down, up) = shown.iter().fold((0.0, 0.0), |(down, up), (_, runtime)| {
                    (down + runtime.state.rates.down, up + runtime.state.rates.up)
                });
                (down >= 1.0 || up >= 1.0)
                    .then(|| format!("↓{} ↑{}", format::rate(down), format::rate(up)))
            }
        };
        (icons, extra)
    }

    pub fn tooltip(&self) -> String {
        let shown = self.shown_servers();
        if shown.is_empty() {
            return "Syncthing".to_owned();
        }
        shown
            .iter()
            .map(|(server, runtime)| {
                format!(
                    "{}: {}",
                    server.name,
                    runtime.state.summary(&server.hidden_folders)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn server_update(&mut self, id: &str, update: ServerUpdate) -> Task<Message> {
        let Some(runtime) = self.runtimes.get(id) else {
            return Task::none();
        };
        let next = runtime.apply(update);
        // The applet of another panel may have saved a new key for it.
        let task = if refused(&runtime.state.link, &next.state.link) {
            load_keys_of(vec![id.to_owned()])
        } else {
            Task::none()
        };
        if let Some(server) = self.config.server(id) {
            let told = notices(&runtime.state, &next.state, server, &self.config);
            if !told.is_empty() && cosmic_applet_notice::leads(APPLET.name) {
                for notice in told {
                    notify(&notice.summary, &notice.body);
                }
            }
        }
        self.runtimes.insert(id.to_owned(), next);
        task
    }

    /// Runs an action on a server in the background.
    fn act<F>(
        &mut self,
        target: Target,
        server: &str,
        action: impl FnOnce(Server) -> F,
    ) -> Task<Message>
    where
        F: Future<Output = Result<(), Error>> + Send + 'static,
    {
        let Some(client) = self
            .runtimes
            .get(server)
            .and_then(|runtime| runtime.client.clone())
        else {
            return Task::none();
        };
        let action = action(client);
        self.start(target, action)
    }

    fn start<F>(&mut self, target: Target, action: F) -> Task<Message>
    where
        F: Future<Output = Result<(), Error>> + Send + 'static,
    {
        self.runs += 1;
        let run = self.runs;
        self.notices.remove(&target);
        self.busy.insert(target.clone(), run);
        cosmic::task::future(async move { Message::Done(target, run, action.await) })
    }

    fn done(&mut self, target: &Target, run: u64, result: Result<(), Error>) -> Task<Message> {
        // Another action on it has started since, and that one will tell how it went.
        if self.busy.get(target) != Some(&run) {
            return Task::none();
        }
        self.busy.remove(target);
        if let Err(error) = result {
            if self.popup.is_some() {
                self.notices.insert(target.clone(), error.to_string());
            } else {
                notify("Syncthing", &error.to_string());
            }
        }
        if *target == Target::Service {
            return self.refresh_unit();
        }
        Task::none()
    }

    fn open_form(&mut self, form: ServerForm) -> Task<Message> {
        self.form = Some(form);
        self.page = Page::Server;
        widget::text_input::focus(first_input())
    }

    fn check_form(&mut self) -> Task<Message> {
        let Some(form) = &self.form else {
            return Task::none();
        };
        let editing = form.editing.as_ref().map(|server| server.id.clone());
        let known_key = editing.as_ref().and_then(|id| self.keys.get(id)).cloned();
        let filled = match form.filled(&self.config.servers, known_key.is_some()) {
            Ok(filled) => filled,
            Err(error) => {
                if let Some(form) = &mut self.form {
                    form.error = Some(error);
                }
                return Task::none();
            }
        };
        let (Some(endpoint), Some(key)) = (filled.endpoint, filled.key.or(known_key)) else {
            return self.save_form();
        };
        if let Some(form) = &mut self.form {
            form.checking = true;
            form.error = None;
            form.can_save_anyway = false;
        }
        let pin = filled.server.cert_sha256;
        cosmic::task::future(async move {
            let server = Server::new(endpoint, &key, pin.as_deref());
            Message::FormChecked(server.check().await)
        })
    }

    fn form_checked(&mut self, result: Result<String, Error>) -> Task<Message> {
        let Some(form) = &mut self.form else {
            return Task::none();
        };
        form.checking = false;
        match result {
            Ok(_) => return self.save_form(),
            Err(Error::Untrusted { fingerprint }) => {
                form.error = Some(if form.pin.is_some() {
                    "The server shows another certificate than the one you trusted.".to_owned()
                } else {
                    "The server's certificate is not one that the web trusts.".to_owned()
                });
                form.offered = Some(fingerprint);
            }
            Err(Error::Unauthorized) => {
                form.error = Some("Syncthing refused the API key.".to_owned());
            }
            Err(error) => {
                form.error = Some(error.to_string());
                form.can_save_anyway = true;
            }
        }
        Task::none()
    }

    fn save_form(&mut self) -> Task<Message> {
        let Some(form) = self.form.take() else {
            return Task::none();
        };
        let editing = form.editing.as_ref().map(|server| server.id.clone());
        let has_key = editing
            .as_ref()
            .is_some_and(|id| self.keys.contains_key(id));
        let filled = match form.filled(&self.config.servers, has_key) {
            Ok(filled) => filled,
            Err(error) => {
                self.form = Some(ServerForm {
                    error: Some(error),
                    ..form
                });
                return Task::none();
            }
        };
        self.page = Page::Settings;
        let Some(key) = filled.key else {
            self.save_servers(self.config.with_server(filled.server));
            return Task::none();
        };
        // The config follows the key, so that the applets of other panels find the key once they
        // see the server.
        let server = filled.server;
        self.keys.insert(server.id.clone(), key.clone());
        self.config.servers = self.config.with_server(server.clone());
        self.renew();
        let (id, name) = (server.id.clone(), server.name.clone());
        cosmic::task::future(
            async move { Message::KeySaved(server, keys::save(id, name, key).await) },
        )
    }

    fn remove_server(&mut self) -> Task<Message> {
        let Some(server) = self.form.take().and_then(|form| form.editing) else {
            return Task::none();
        };
        self.page = Page::Settings;
        self.keys.remove(&server.id);
        self.save_servers(self.config.without_server(&server.id));
        if server.local {
            return Task::none();
        }
        cosmic::iced::Task::future(keys::forget(server.id)).discard()
    }

    fn detect_local(&mut self) {
        self.local = discover::discover();
        if self.local.is_some() && !self.has_local() {
            let mut servers = self.config.servers.clone();
            servers.insert(0, ServerConfig::local());
            self.save_servers(servers);
        } else {
            self.renew();
        }
    }

    fn set_notify(&mut self, kind: Notify, on: bool) {
        self.save(|config, handler| match kind {
            Notify::Errors => config.set_notify_errors(handler, on),
            Notify::Pending => config.set_notify_pending(handler, on),
            Notify::Finished => config.set_notify_finished(handler, on),
            Notify::Offline => config.set_notify_offline(handler, on),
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
                        &format!("Syncthing applet {version} is available"),
                        "Open the Syncthing applet to update.",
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
        let mut app = Self {
            core,
            popup: None,
            page: Page::Main,
            config_handler: None,
            config,
            runtimes: BTreeMap::new(),
            local: None,
            keys: HashMap::new(),
            keys_loaded: false,
            looking: Arc::new(AtomicBool::new(false)),
            toggled: HashSet::new(),
            busy: BTreeMap::new(),
            notices: BTreeMap::new(),
            runs: 0,
            unit: UnitState::Missing,
            form: None,
            upgrade: Upgrade {
                kind: InstallKind::Other,
                available: None,
                installing: false,
                error: None,
            },
        };
        app.renew();
        app
    }

    /// Puts a server's state in place, for pictures and tests.
    pub fn set_state(&mut self, id: &str, runtime: Runtime) {
        self.runtimes.insert(id.to_owned(), runtime);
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
        app.local = discover::discover();
        if !app.config.local_checked {
            app.save(|config, handler| config.set_local_checked(handler, true));
            if app.local.is_some() && !app.has_local() {
                let servers = app.config.with_server(ServerConfig::local());
                app.save(|config, handler| config.set_servers(handler, servers));
            }
        }
        app.renew();
        let mut tasks = vec![app.load_keys(), app.refresh_unit()];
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
                    self.popup = None;
                    self.looking.store(false, Ordering::Relaxed);
                    self.page = Page::Main;
                    self.notices.clear();
                    self.form.take_if(|form| !form.checking);
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Config(config) => {
                self.config = config;
                self.renew();
                let missing = self.keys_missing();
                if self.keys_loaded && !missing.is_empty() {
                    return load_keys_of(missing);
                }
            }
            Message::Server(id, update) => return self.server_update(&id, *update),
            Message::Keys(keys::Keys(keys)) => {
                self.keys.extend(keys);
                self.keys_loaded = true;
                self.renew();
            }
            Message::KeySaved(server, result) => {
                if let Err(error) = result {
                    self.notices.insert(
                        Target::Server(server.id.clone()),
                        format!("The key is not kept for the next start: {error}"),
                    );
                }
                // Unless it was removed in the meantime.
                if self.config.server(&server.id).is_some() {
                    self.save_servers(self.config.with_server(server));
                }
            }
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
            Message::Page(page) => {
                if page != Page::Server {
                    self.form = None;
                }
                self.page = page;
            }
            Message::PauseFolder(server, folder, paused) => {
                let target = Target::Folder(server.clone(), folder.clone());
                return self.act(target, &server, |client| async move {
                    client.pause_folder(&folder, paused).await
                });
            }
            Message::Rescan(server, folder) => {
                let target = match &folder {
                    Some(folder) => Target::Folder(server.clone(), folder.clone()),
                    None => Target::Server(server.clone()),
                };
                return self.act(target, &server, |client| async move {
                    client.rescan(folder.as_deref()).await
                });
            }
            Message::PauseDevice(server, device, paused) => {
                let target = Target::Device(server.clone(), device.clone());
                return self.act(target, &server, |client| async move {
                    client.pause_device(&device, paused).await
                });
            }
            Message::PauseAll(server, paused) => {
                let target = Target::Server(server.clone());
                return self.act(target, &server, |client| async move {
                    client.pause_all(paused).await
                });
            }
            Message::RunService(command) => {
                return self.start(Target::Service, async move {
                    Service::session().await.run(command).await
                });
            }
            Message::Unit(state) => self.unit = state,
            Message::RefreshUnit => return self.refresh_unit(),
            Message::Done(target, run, result) => return self.done(&target, run, result),
            Message::Dismiss(target) => {
                self.notices.remove(&target);
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::OpenPath(path) => open_path(&path),
            Message::EditServer(id) => {
                let form = id
                    .and_then(|id| self.config.server(&id))
                    .map_or_else(ServerForm::new, ServerForm::edit);
                return self.open_form(form);
            }
            Message::FormInput(field, Typed(value)) => {
                if let Some(form) = self.form.as_mut().filter(|form| !form.checking) {
                    form.set(field, value);
                }
            }
            Message::FormShowKey => {
                if let Some(form) = &mut self.form {
                    form.key_shown = !form.key_shown;
                }
            }
            Message::FormSubmit => return self.check_form(),
            Message::FormSaveAnyway => return self.save_form(),
            Message::FormTrust => {
                if let Some(form) = &mut self.form {
                    form.pin = form.offered.take();
                }
                return self.check_form();
            }
            Message::FormChecked(result) => return self.form_checked(result),
            Message::FormRemove => return self.remove_server(),
            Message::FormCancel => {
                self.form = None;
                self.page = Page::Settings;
            }
            Message::DetectLocal => self.detect_local(),
            Message::SetEnabled(id, enabled) => {
                if let Some(server) = self.config.server(&id) {
                    let server = ServerConfig {
                        enabled,
                        ..server.clone()
                    };
                    self.save_servers(self.config.with_server(server));
                }
            }
            Message::SetPanelMode(mode) => {
                self.save(|config, handler| config.set_panel_mode(handler, mode));
            }
            Message::SetPanelExtra(extra) => {
                self.save(|config, handler| config.set_panel_extra(handler, extra));
            }
            Message::SetPanelColors(colored) => {
                self.save(|config, handler| config.set_panel_colors(handler, colored));
            }
            Message::SetOnlyAttention(only) => {
                self.save(|config, handler| config.set_only_attention(handler, only));
            }
            Message::SetHidden(server, folder, hidden) => {
                let servers = self.config.with_hidden(&server, &folder, hidden);
                self.save_servers(servers);
            }
            Message::SetNotify(kind, on) => self.set_notify(kind, on),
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
            Message::Restart => {
                cosmic_applet_update::restart();
            }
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
        for (id, runtime) in &self.runtimes {
            if let Some(watch) = runtime.watch(id, &self.looking) {
                subscriptions.push(
                    watch
                        .subscription()
                        .map(|(id, update)| Message::Server(id, Box::new(update))),
                );
            }
        }
        if self.popup.is_some() && self.has_local() {
            subscriptions.push(cosmic::iced::time::every(UNIT_TICK).map(|_| Message::RefreshUnit));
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
        let (icons, extra) = self.panel();
        let button = view::panel::button(
            &icons,
            extra.as_deref(),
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
        // Without this, the panel gives the button room for one icon.
        applet.autosize_window(tooltip).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn load_keys_of(servers: Vec<String>) -> Task<Message> {
    cosmic::task::future(async move { Message::Keys(keys::load(servers).await) })
}

/// Whether Syncthing has just refused the key it took before.
fn refused(before: &Link, after: &Link) -> bool {
    let unauthorized = |link: &Link| matches!(link, Link::Down(Error::Unauthorized));
    unauthorized(after) && !unauthorized(before)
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
