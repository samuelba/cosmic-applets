//! The applet: its state, what each message does, and the panel button.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::window::Id;
use cosmic::iced::{Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_vpn_core::{Command, Connection, Error, Event, Fix, Outcome, Status, VpnKind};
use cosmic_vpn_tailscale::{FileTarget, Tailscale, WaitingFile};
use semver::Version;

use crate::config::Config;
use crate::icons::{self, PanelState};
use crate::{backends, view};

pub const APP_ID: &str = "dev.samuelba.CosmicVpnApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-vpn-applet";
/// How often the status is read again, on top of what the daemons push: while the popup is
/// open, and while it is closed.
const POLL_OPEN: Duration = Duration::from_secs(5);
const POLL_CLOSED: Duration = Duration::from_secs(30);

/// The parts of a VPN's section that fold open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    ExitNodes,
    Networks,
    Devices,
    Profiles,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Taildrop,
    Settings,
}

/// One VPN as the applet knows it.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct Vpn {
    pub kind: VpnKind,
    pub installed: bool,
    pub status: Option<Status>,
    /// Why the status cannot be read, e.g. the daemon is not running.
    pub unavailable: Option<Error>,
    /// Why the last command failed, until dismissed.
    pub notice: Option<Error>,
    /// A command is running.
    pub busy: bool,
    loading: bool,
    /// A change came in while the status was loading: load it again after.
    stale: bool,
}

impl Vpn {
    fn new(kind: VpnKind) -> Self {
        Self {
            kind,
            installed: backends::installed(kind),
            status: None,
            unavailable: None,
            notice: None,
            busy: false,
            loading: false,
            stale: false,
        }
    }

    pub fn connection(&self) -> Option<&Connection> {
        self.status.as_ref().map(|status| &status.connection)
    }
}

#[derive(Debug, Default)]
pub struct Taildrop {
    pub files: Vec<WaitingFile>,
    pub targets: Vec<FileTarget>,
    pub loaded: bool,
    /// What happened last, for the user.
    pub message: Option<String>,
    pub working: bool,
}

#[derive(Debug)]
pub struct Update {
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
    pub vpns: BTreeMap<VpnKind, Vpn>,
    pub open: HashSet<(VpnKind, Section)>,
    pub taildrop: Taildrop,
    pub update: Update,
    /// What was copied last, shown until the next tick.
    pub copied: Option<String>,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("popup", &self.popup)
            .field("page", &self.page)
            .field("vpns", &self.vpns)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    Config(Config),
    Tick,
    Status(VpnKind, Result<Box<Status>, Error>),
    Daemon(VpnKind, Event),
    Run(VpnKind, Command),
    Ran(VpnKind, Result<Outcome, Error>),
    Fix(VpnKind, Fix),
    Fixed(VpnKind, Result<(), String>),
    Dismiss(VpnKind),
    Toggle(VpnKind, Section),
    Copy(String),
    Page(Page),
    OpenUrl(String),
    SetShow(VpnKind, bool),
    SetCheckUpdates(bool),
    TaildropLoad,
    TaildropLoaded(Result<(Vec<WaitingFile>, Vec<FileTarget>), Error>),
    TaildropPick {
        target: String,
        name: String,
    },
    TaildropSent {
        name: String,
        result: Result<usize, Error>,
    },
    /// Saves one waiting file, or all of them.
    TaildropSave(Option<String>),
    TaildropSaved(Result<Vec<PathBuf>, Error>),
    TaildropDelete(String),
    TaildropOpenFolder,
    TaildropPickFolder,
    TaildropFolder(Option<PathBuf>),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

impl App {
    fn shown(&self) -> impl Iterator<Item = &Vpn> {
        self.vpns
            .values()
            .filter(|vpn| vpn.installed && self.config.shows(vpn.kind))
    }

    pub fn visible(&self) -> Vec<&Vpn> {
        self.shown().collect()
    }

    pub fn panel_state(&self) -> PanelState {
        panel_state(&self.visible())
    }

    fn tooltip(&self) -> String {
        let parts: Vec<String> = self
            .shown()
            .map(|vpn| {
                let state = match (&vpn.status, &vpn.unavailable) {
                    (_, Some(_)) => "Not running",
                    (Some(status), None) => status.connection.label(),
                    (None, None) => "…",
                };
                format!("{}: {state}", vpn.kind)
            })
            .collect();
        if parts.is_empty() {
            "VPN".to_owned()
        } else {
            parts.join("\n")
        }
    }

    /// Reads a VPN's status, unless a read is running: then it reads again once that ends.
    fn load(&mut self, kind: VpnKind) -> Task<Message> {
        let Some(vpn) = self.vpns.get_mut(&kind) else {
            return Task::none();
        };
        vpn.installed = backends::installed(kind);
        if !vpn.installed || !self.config.shows(kind) {
            return Task::none();
        }
        if vpn.loading {
            vpn.stale = true;
            return Task::none();
        }
        vpn.loading = true;
        cosmic::task::future(async move {
            Message::Status(kind, backends::status(kind).await.map(Box::new))
        })
    }

    fn load_all(&mut self) -> Task<Message> {
        let tasks: Vec<_> = VpnKind::ALL.iter().map(|kind| self.load(*kind)).collect();
        Task::batch(tasks)
    }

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

    fn update_due(&self) -> bool {
        if !self.config.check_updates || self.update.installing {
            return false;
        }
        let last = (self.config.last_update_check > 0)
            .then(|| UNIX_EPOCH + Duration::from_secs(self.config.last_update_check));
        cosmic_applet_update::due(last, SystemTime::now())
    }

    fn taildrop_load() -> Task<Message> {
        cosmic::task::future(async {
            let tailscale = Tailscale::default();
            let loaded = async {
                let files = tailscale.waiting_files().await?;
                let targets = tailscale.file_targets().await?;
                Ok((files, targets))
            }
            .await;
            Message::TaildropLoaded(loaded)
        })
    }

    /// The installed version is newer than the running one: a restart finishes the update.
    pub fn restart_pending(&self) -> Option<&Version> {
        match &self.update.kind {
            InstallKind::Script {
                installed: Some(installed),
            } => {
                let running = Version::parse(APPLET.version).ok()?;
                (installed > &running).then_some(installed)
            }
            _ => None,
        }
    }
}

/// What the panel icon shows for these VPNs: connected beats connecting beats needing the user.
pub fn panel_state(vpns: &[&Vpn]) -> PanelState {
    let connected = |vpn: &Vpn| vpn.connection() == Some(&Connection::Connected);
    let connecting = |vpn: &Vpn| vpn.busy || vpn.connection() == Some(&Connection::Connecting);
    let attention = |vpn: &Vpn| {
        vpn.unavailable.is_some()
            || matches!(
                vpn.connection(),
                Some(Connection::NeedsLogin { .. } | Connection::NeedsApproval)
            )
    };
    if vpns.iter().copied().any(connected) {
        PanelState::Connected
    } else if vpns.iter().copied().any(connecting) {
        PanelState::Connecting
    } else if vpns.iter().copied().any(attention) {
        PanelState::Attention
    } else {
        PanelState::Disconnected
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
        let (config_handler, config) = crate::config::load(APP_ID);
        let running = std::env::current_exe().ok();
        let mut app = Self {
            core,
            popup: None,
            page: Page::Main,
            config_handler,
            config,
            vpns: VpnKind::ALL
                .iter()
                .map(|kind| (*kind, Vpn::new(*kind)))
                .collect(),
            open: HashSet::new(),
            taildrop: Taildrop::default(),
            update: Update {
                kind: APPLET.install_kind(running.as_deref()),
                available: None,
                installing: false,
                error: None,
            },
            copied: None,
        };
        let mut tasks = vec![app.load_all()];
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
                    self.page = Page::Main;
                    self.copied = None;
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Config(config) => {
                let changed = VpnKind::ALL
                    .iter()
                    .any(|kind| self.config.shows(*kind) != config.shows(*kind));
                self.config = config;
                if changed {
                    return self.load_all();
                }
            }
            Message::Tick => {
                self.copied = None;
                let mut tasks = vec![self.load_all()];
                if self.update_due() {
                    tasks.push(cosmic::task::message(Message::CheckUpdate));
                }
                return Task::batch(tasks);
            }
            Message::Status(kind, result) => {
                let Some(vpn) = self.vpns.get_mut(&kind) else {
                    return Task::none();
                };
                vpn.loading = false;
                match result {
                    Ok(status) => {
                        vpn.status = Some(*status);
                        vpn.unavailable = None;
                    }
                    Err(error) => {
                        vpn.status = None;
                        vpn.unavailable = Some(error);
                    }
                }
                if std::mem::take(&mut vpn.stale) {
                    return self.load(kind);
                }
            }
            Message::Daemon(kind, event) => match event {
                Event::Changed => return self.load(kind),
                Event::OpenUrl(url) => open_url(&url),
                Event::FilesWaiting => {
                    if cosmic_applet_notice::leads(APPLET.name) {
                        notify("Files arrived", "Open the VPN applet to save them.");
                    }
                    if self.page == Page::Taildrop {
                        return Self::taildrop_load();
                    }
                }
            },
            Message::Run(kind, command) => {
                let Some(vpn) = self.vpns.get_mut(&kind) else {
                    return Task::none();
                };
                if vpn.busy {
                    return Task::none();
                }
                vpn.busy = true;
                vpn.notice = None;
                return cosmic::task::future(async move {
                    Message::Ran(kind, backends::run(kind, command).await)
                });
            }
            Message::Ran(kind, result) => {
                if let Some(vpn) = self.vpns.get_mut(&kind) {
                    vpn.busy = false;
                    match result {
                        Ok(Outcome::OpenUrl(url)) => open_url(&url),
                        Ok(Outcome::Done) => {}
                        Err(error) => vpn.notice = Some(error),
                    }
                }
                return self.load(kind);
            }
            Message::Fix(kind, fix) => {
                if let Some(vpn) = self.vpns.get_mut(&kind) {
                    vpn.busy = true;
                }
                return cosmic::task::future(
                    async move { Message::Fixed(kind, run_fix(&fix).await) },
                );
            }
            Message::Fixed(kind, result) => {
                if let Some(vpn) = self.vpns.get_mut(&kind) {
                    vpn.busy = false;
                    vpn.notice = result.err().map(Error::Daemon);
                }
                return self.load(kind);
            }
            Message::Dismiss(kind) => {
                if let Some(vpn) = self.vpns.get_mut(&kind) {
                    vpn.notice = None;
                }
            }
            Message::Toggle(kind, section) => {
                if !self.open.remove(&(kind, section)) {
                    self.open.insert((kind, section));
                }
            }
            Message::Copy(text) => {
                self.copied = Some(text.clone());
                return cosmic::iced::clipboard::write(text);
            }
            Message::Page(page) => {
                self.page = page;
                if page == Page::Taildrop {
                    self.taildrop.message = None;
                    return Self::taildrop_load();
                }
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::SetShow(kind, show) => {
                self.save(|config, handler| match kind {
                    VpnKind::Tailscale => config.set_show_tailscale(handler, show),
                    VpnKind::NetBird => config.set_show_netbird(handler, show),
                });
                return self.load(kind);
            }
            Message::SetCheckUpdates(check) => {
                self.save(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.update.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::TaildropLoad => return Self::taildrop_load(),
            Message::TaildropLoaded(result) => {
                self.taildrop.loaded = true;
                match result {
                    Ok((files, targets)) => {
                        self.taildrop.files = files;
                        self.taildrop.targets = targets;
                    }
                    Err(error) => self.taildrop.message = Some(error.to_string()),
                }
            }
            Message::TaildropPick { target, name } => {
                self.taildrop.working = true;
                self.taildrop.message = None;
                return cosmic::task::future(async move {
                    let paths = choose_files(&name).await;
                    let result = send_files(&target, &paths).await;
                    Message::TaildropSent { name, result }
                });
            }
            Message::TaildropSent { name, result } => {
                self.taildrop.working = false;
                self.taildrop.message = match result {
                    Ok(0) => None,
                    Ok(1) => Some(format!("Sent 1 file to {name}.")),
                    Ok(count) => Some(format!("Sent {count} files to {name}.")),
                    Err(error) => Some(format!("Sending to {name} failed: {error}")),
                };
            }
            Message::TaildropSave(name) => {
                let names: Vec<String> = match name {
                    Some(name) => vec![name],
                    None => self
                        .taildrop
                        .files
                        .iter()
                        .map(|file| file.name.clone())
                        .collect(),
                };
                let dir = self.config.taildrop_dir();
                self.taildrop.working = true;
                return cosmic::task::future(async move {
                    Message::TaildropSaved(save_files(&names, &dir).await)
                });
            }
            Message::TaildropSaved(result) => {
                self.taildrop.working = false;
                self.taildrop.message = Some(match result {
                    Ok(saved) if saved.len() == 1 => format!("Saved {}.", saved[0].display()),
                    Ok(saved) => format!(
                        "Saved {} files to {}.",
                        saved.len(),
                        self.config.taildrop_dir().display()
                    ),
                    Err(error) => format!("Saving failed: {error}"),
                });
                return Self::taildrop_load();
            }
            Message::TaildropDelete(name) => {
                return cosmic::task::future(async move {
                    match Tailscale::default().delete_file(&name).await {
                        Ok(()) => Message::TaildropLoad,
                        Err(error) => Message::TaildropLoaded(Err(error)),
                    }
                });
            }
            Message::TaildropOpenFolder => open_path(&self.config.taildrop_dir()),
            Message::TaildropPickFolder => {
                return cosmic::task::future(async {
                    let folder = cosmic::dialog::file_chooser::open::Dialog::new()
                        .title("Save Taildrop files in")
                        .open_folder()
                        .await
                        .ok()
                        .and_then(|response| response.url().to_file_path().ok());
                    Message::TaildropFolder(folder)
                });
            }
            Message::TaildropFolder(folder) => {
                if let Some(folder) = folder {
                    let folder = folder.to_string_lossy().into_owned();
                    self.save(|config, handler| config.set_taildrop_dir(handler, folder));
                }
            }
            Message::CheckUpdate => {
                return cosmic::task::future(async {
                    Message::UpdateChecked(APPLET.check().await)
                });
            }
            Message::UpdateChecked(result) => self.update_checked(result),
            Message::InstallUpdate => {
                let Some(release) = self.update.available.clone() else {
                    return Task::none();
                };
                self.update.installing = true;
                self.update.error = None;
                return cosmic::task::future(async move {
                    Message::UpdateInstalled(APPLET.install(release.version).await)
                });
            }
            Message::UpdateInstalled(result) => {
                self.update.installing = false;
                match result {
                    Ok(()) => return cosmic::task::message(Message::Restart),
                    Err(error) => self.update.error = Some(error.to_string()),
                }
            }
            Message::CheckReplaced => {
                if APPLET.replaced(&self.update.kind) {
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
        let every = if self.popup.is_some() {
            POLL_OPEN
        } else {
            POLL_CLOSED
        };
        let mut subscriptions = vec![
            cosmic::iced::time::every(every).map(|_| Message::Tick),
            self.core
                .watch_config::<Config>(APP_ID)
                .map(|update| Message::Config(update.config)),
        ];
        for vpn in self.shown() {
            subscriptions.push(
                Subscription::run_with(vpn.kind, backends::watch)
                    .map(|(kind, event)| Message::Daemon(kind, event)),
            );
        }
        if matches!(self.update.kind, InstallKind::Script { .. }) {
            subscriptions.push(
                cosmic::iced::time::every(cosmic_applet_update::REPLACED_EVERY)
                    .map(|_| Message::CheckReplaced),
            );
        }
        Subscription::batch(subscriptions)
    }

    fn view(&self) -> Element<'_, Message> {
        let open = self.popup;
        let button = self
            .core
            .applet
            .icon_button_from_handle(icons::handle(self.panel_state()))
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = open {
                    return Message::Surface(destroy_popup(id));
                }
                Message::Surface(app_popup::<App>(
                    |_| cosmic::surface::action::LiveSettings::default(),
                    move |state: &mut App| {
                        let id = Id::unique();
                        state.popup = Some(id);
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
        self.core
            .applet
            .applet_tooltip(
                button,
                self.tooltip(),
                self.popup.is_some(),
                Message::Surface,
                None,
            )
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

impl App {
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
                        &format!("VPN applet {version} is available"),
                        "Open the VPN applet to update.",
                    );
                    self.save(|config, handler| config.set_notified_version(handler, version));
                }
                self.update.available = Some(release);
            }
            Ok(None) => self.update.available = None,
            Err(error) => tracing::info!(%error, "cannot look for a new release"),
        }
    }
}

async fn run_fix(fix: &Fix) -> Result<(), String> {
    let status = tokio::process::Command::new(&fix.program)
        .args(&fix.args)
        .status()
        .await
        .map_err(|error| format!("cannot run {}: {error}", fix.program))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{fix} did not succeed ({status})"))
    }
}

async fn choose_files(target: &str) -> Vec<PathBuf> {
    let chosen = cosmic::dialog::file_chooser::open::Dialog::new()
        .title(format!("Send files to {target}"))
        .open_files()
        .await;
    match chosen {
        Ok(response) => response
            .urls()
            .iter()
            .filter_map(|url| url.to_file_path().ok())
            .collect(),
        Err(error) => {
            tracing::debug!(%error, "no files chosen");
            Vec::new()
        }
    }
}

/// Sends the files one after the other; stops at the first that fails.
async fn send_files(target: &str, paths: &[PathBuf]) -> Result<usize, Error> {
    let tailscale = Tailscale::default();
    for path in paths {
        tailscale.send_file(target, path).await?;
    }
    Ok(paths.len())
}

async fn save_files(names: &[String], dir: &std::path::Path) -> Result<Vec<PathBuf>, Error> {
    let tailscale = Tailscale::default();
    let mut saved = Vec::new();
    for name in names {
        saved.push(tailscale.save_file(name, dir).await?);
    }
    Ok(saved)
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

/// Opens a web page; anything else the daemons might name is refused.
fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        tracing::warn!(url, "not opening a page that is not on the web");
        return;
    }
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

fn open_path(path: &std::path::Path) {
    if let Err(error) = std::fs::create_dir_all(path).and_then(|()| open::that_detached(path)) {
        tracing::warn!(%error, path = %path.display(), "cannot open the folder");
    }
}

/// Shows a desktop notification without holding up the applet.
fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("VPN")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vpn(kind: VpnKind, connection: Option<Connection>) -> Vpn {
        let mut vpn = Vpn {
            kind,
            installed: true,
            status: None,
            unavailable: None,
            notice: None,
            busy: false,
            loading: false,
            stale: false,
        };
        if let Some(connection) = connection {
            let mut status = Status::new(kind);
            status.connection = connection;
            vpn.status = Some(status);
        }
        vpn
    }

    #[test]
    fn the_panel_shows_the_best_state() {
        let off = vpn(VpnKind::Tailscale, Some(Connection::Disconnected));
        let on = vpn(VpnKind::NetBird, Some(Connection::Connected));
        let login = vpn(VpnKind::NetBird, Some(Connection::NeedsLogin { url: None }));
        let mut busy = off.clone();
        busy.busy = true;
        let mut down = vpn(VpnKind::NetBird, None);
        down.unavailable = Some(Error::NotRunning("down".into()));

        assert_eq!(panel_state(&[&off, &on]), PanelState::Connected);
        assert_eq!(panel_state(&[&busy, &login]), PanelState::Connecting);
        assert_eq!(panel_state(&[&off, &login]), PanelState::Attention);
        assert_eq!(panel_state(&[&off, &down]), PanelState::Attention);
        assert_eq!(panel_state(&[&off]), PanelState::Disconnected);
        assert_eq!(panel_state(&[]), PanelState::Disconnected);
    }
}
