//! The applet: its state, what each message does, and the panel button.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::applet::token::subscription::{
    TokenRequest, TokenUpdate, activation_token_subscription,
};
use cosmic::cctk::sctk::reexports::calloop::channel::Sender as TokenSender;
use cosmic::cosmic_config;
use cosmic::iced::window::Id;
use cosmic::iced::{Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_network_core::{Error, KeyKind, Network, Overview, Ssid, panel};
use cosmic_network_manager::{AgentEvent, Client, NewNetwork};
use semver::Version;

use crate::config::{self, Config};
use crate::desktop::{notify, open_settings, open_url};
use crate::forms::{JoinField, JoinForm, PromptForm, Typed};
use crate::network::{self, Event};
use crate::view;

pub const APP_ID: &str = "dev.samuelba.CosmicNetworkApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-network-applet";
/// How often to see whether the six-hourly look for an update is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);
/// How often to look for Wi-Fi networks while the popup is open.
const SCAN: Duration = Duration::from_secs(15);
/// How long "Copied" stays.
const COPIED: Duration = Duration::from_secs(3);

/// The parts that fold open.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fold {
    /// An interface's profiles and details, by its device.
    Interface(String),
    /// A network's profiles, when it has several.
    Network(String, Ssid, KeyKind),
    /// The networks without a profile.
    Others(String),
}

/// What an action works on. A new action on it takes the place of the last one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// By its D-Bus path.
    Device(String),
    /// By its UUID.
    Vpn(String),
    Radios,
}

/// What an action does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// Brings up the profile with this UUID, or the new network with this name.
    Connect(String),
    /// Brings an interface up with the profile that NetworkManager chooses.
    TurnOn,
    TurnOff,
    Radios,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Busy {
    pub(crate) run: u64,
    pub work: Work,
}

impl Busy {
    /// Whether it brings up this profile, by its UUID, or this new network, by its name.
    pub fn connects(&self, what: &str) -> bool {
        matches!(&self.work, Work::Connect(coming) if coming == what)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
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
    client: Option<Client>,
    /// `None` until NetworkManager has answered for the first time.
    pub overview: Option<Overview>,
    pub open: HashSet<Fold>,
    pub busy: BTreeMap<Target, Busy>,
    /// Why the last action on each did not work, until dismissed.
    pub notices: BTreeMap<Target, String>,
    runs: u64,
    pub join: Option<JoinForm>,
    /// Questions from NetworkManager. The first one is shown.
    pub prompts: Vec<PromptForm>,
    pub update: Update,
    /// What was copied last, shown for a moment.
    pub copied: Option<String>,
    /// Labels being typed, by interface name, until they are saved.
    pub label_drafts: HashMap<String, String>,
    tokens: Option<TokenSender<TokenRequest>>,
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
    Token(TokenUpdate),
    Network(Event),
    Scan,
    Tick,
    Toggle(Fold),
    Page(Page),
    /// Brings up a profile on an interface.
    Switch {
        device: String,
        profile: String,
        uuid: String,
    },
    Disconnect(String),
    /// Brings an interface up with the profile used last.
    Connect(String),
    SetVpn(String, bool),
    SetWifi(bool),
    SetAirplane(bool),
    Done(Target, u64, Result<(), Error>),
    Dismiss(Target),
    /// Connects to a network without a profile, or asks for its password first.
    Join(String, Box<Network>),
    JoinInput(JoinField, Typed),
    JoinCheck(bool),
    JoinShow,
    JoinSubmit,
    JoinCancel,
    PromptInput(String, Typed),
    PromptShow,
    PromptSubmit,
    PromptCancel,
    Copy(String),
    CopiedOver(String),
    OpenUrl(String),
    /// Opens a page of COSMIC Settings.
    OpenSettings(&'static str),
    SetCheckUpdates(bool),
    SetShowWifiName(bool),
    /// A label being typed for an interface, by its name.
    LabelInput(String, String),
    /// Keeps the label typed for an interface.
    SaveLabel(String),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

/// The input that a question or a login starts with.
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

    /// Keeps the label typed for an interface, if one was.
    fn save_label(&mut self, interface: &str) {
        let Some(text) = self.label_drafts.remove(interface) else {
            return;
        };
        let labels = config::with_label(&self.config.interface_labels, interface, &text);
        if labels != self.config.interface_labels {
            self.save(|config, handler| config.set_interface_labels(handler, labels));
        }
    }

    fn save_labels(&mut self) {
        let typed: Vec<String> = self.label_drafts.keys().cloned().collect();
        for interface in typed {
            self.save_label(&interface);
        }
    }

    /// Runs an action on `target` in the background.
    fn run<F>(
        &mut self,
        target: Target,
        work: Work,
        action: impl FnOnce(Client) -> F,
    ) -> Task<Message>
    where
        F: Future<Output = Result<(), Error>> + Send + 'static,
    {
        let Some(client) = self.client.clone() else {
            return Task::none();
        };
        self.runs += 1;
        let run = self.runs;
        self.notices.remove(&target);
        self.busy.insert(target.clone(), Busy { run, work });
        let action = action(client);
        cosmic::task::future(async move { Message::Done(target, run, action.await) })
    }

    fn done(&mut self, target: Target, run: u64, result: Result<(), Error>) {
        // Another action on it has started since, and that one will tell how it went.
        if self.busy.get(&target).is_none_or(|busy| busy.run != run) {
            return;
        }
        self.busy.remove(&target);
        let joining = self
            .join
            .as_ref()
            .is_some_and(|form| form.working && target == Target::Device(form.device.clone()));
        let failure = match result {
            Ok(()) | Err(Error::Replaced) => None,
            Err(error) => Some(error.to_string()),
        };
        match (failure, joining) {
            (None, true) => self.join = None,
            (Some(failure), true) => {
                if self.popup.is_none() {
                    notify(&self.name_of(&target), &failure);
                }
                if let Some(form) = &mut self.join {
                    form.working = false;
                    form.error = Some(failure);
                }
            }
            (Some(failure), false) if self.popup.is_none() => {
                notify(&self.name_of(&target), &failure);
            }
            (Some(failure), false) => {
                self.notices.insert(target, failure);
            }
            (None, false) => {}
        }
    }

    fn name_of(&self, target: &Target) -> String {
        let overview = self.overview.as_ref();
        match target {
            Target::Device(device) => overview
                .and_then(|overview| overview.interface(device))
                .map(|interface| interface.name.clone()),
            Target::Vpn(uuid) => overview
                .and_then(|overview| overview.vpn(uuid))
                .map(|vpn| vpn.name.clone()),
            Target::Radios => None,
        }
        .unwrap_or_else(|| "Network".to_owned())
    }

    fn network_event(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Ready(client) => self.client = Some(client),
            Event::Overview(overview) => {
                if let Some(form) = &mut self.join {
                    form.follow(&overview);
                }
                self.overview = Some(*overview);
            }
            Event::Agent(AgentEvent::Ask(prompt)) => {
                if self.popup.is_none() {
                    notify(
                        &format!("{} needs a password", prompt.name),
                        "Open the network applet to enter it.",
                    );
                }
                // The password was refused, so the question takes the place of the login.
                self.join
                    .take_if(|form| form.working && form.network.ssid.to_string() == prompt.name);
                self.prompts.push(PromptForm::new(prompt));
                if self.popup.is_some() && self.prompts.len() == 1 {
                    return widget::text_input::focus(first_input());
                }
            }
            Event::Agent(AgentEvent::Withdraw(id)) => {
                self.prompts.retain(|form| form.prompt.id != id);
            }
            Event::Lost => {
                self.client = None;
                self.overview = Some(Overview::default());
                self.busy.clear();
                self.prompts.clear();
                self.join = None;
            }
        }
        Task::none()
    }

    fn set_vpn(&mut self, uuid: String, on: bool) -> Task<Message> {
        let Some(vpn) = self
            .overview
            .as_ref()
            .and_then(|overview| overview.vpn(&uuid))
            .cloned()
        else {
            return Task::none();
        };
        let target = Target::Vpn(uuid.clone());
        if on {
            return self.run(target, Work::Connect(uuid), |client| async move {
                client.activate(&vpn.profile, None).await
            });
        }
        match vpn.active {
            Some(active) => self.run(target, Work::TurnOff, |client| async move {
                client.deactivate(&active).await
            }),
            None => Task::none(),
        }
    }

    fn set_airplane(&mut self, on: bool) -> Task<Message> {
        let Some(overview) = &self.overview else {
            return Task::none();
        };
        let radios = if on {
            let radios = overview.radios.on();
            self.save(|config, handler| {
                config.set_radios_before_airplane(handler, config::names(radios))
            });
            radios.switched(false)
        } else {
            self.config.radios_after_airplane()
        };
        self.run(Target::Radios, Work::Radios, |client| async move {
            client.set_radios(radios).await
        })
    }

    fn start_join(&mut self, device: String, network: Network) -> Task<Message> {
        if self
            .join
            .as_ref()
            .is_some_and(|form| form.is_for(&device, &network))
        {
            self.join = None;
            return Task::none();
        }
        let form = JoinForm::new(device, network);
        match form.network.security.key_kind() {
            KeyKind::Wep => self.open_settings("wireless"),
            KeyKind::Open => {
                let network = form.ready();
                self.join = None;
                network.map_or_else(Task::none, |network| self.connect_new(network))
            }
            KeyKind::Password | KeyKind::Enterprise => {
                self.join = Some(form);
                widget::text_input::focus(first_input())
            }
        }
    }

    fn connect_new(&mut self, network: NewNetwork) -> Task<Message> {
        let target = Target::Device(network.device.clone());
        let work = Work::Connect(network.ssid.to_string());
        self.run(
            target,
            work,
            |client| async move { client.join(&network).await },
        )
    }

    fn answer_prompt(&mut self, cancel: bool) -> Task<Message> {
        let Some(form) = self.prompts.first() else {
            return Task::none();
        };
        let secrets = form.ready();
        if secrets.is_none() && !cancel {
            return Task::none();
        }
        if let Some(client) = &self.client {
            client.answer(form.prompt.id, secrets.filter(|_| !cancel));
        }
        self.prompts.remove(0);
        if self.prompts.is_empty() {
            return Task::none();
        }
        widget::text_input::focus(first_input())
    }

    fn scan(&self) -> Task<Message> {
        let (Some(client), Some(overview)) = (self.client.clone(), &self.overview) else {
            return Task::none();
        };
        if !overview.wifi_enabled {
            return Task::none();
        }
        let devices: Vec<String> = overview
            .interfaces
            .iter()
            .filter(|interface| interface.kind == cosmic_network_core::InterfaceKind::Wifi)
            .map(|interface| interface.device.clone())
            .collect();
        cosmic::iced::Task::future(async move {
            for device in devices {
                client.scan(&device).await;
            }
        })
        .discard()
    }

    fn open_settings(&self, page: &'static str) -> Task<Message> {
        let asked = self.tokens.as_ref().is_some_and(|tokens| {
            tokens
                .send(TokenRequest {
                    app_id: APP_ID.to_owned(),
                    exec: page.to_owned(),
                })
                .is_ok()
        });
        if !asked {
            open_settings(page, None);
        }
        Task::none()
    }

    fn update_due(&self) -> bool {
        if !self.config.check_updates || self.update.installing {
            return false;
        }
        let last = (self.config.last_update_check > 0)
            .then(|| UNIX_EPOCH + Duration::from_secs(self.config.last_update_check));
        cosmic_applet_update::due(last, SystemTime::now())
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
                        &format!("Network applet {version} is available"),
                        "Open the network applet to update.",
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
        let running = std::env::current_exe().ok();
        let app = Self {
            core,
            popup: None,
            page: Page::Main,
            config_handler,
            config,
            client: None,
            overview: None,
            open: HashSet::new(),
            busy: BTreeMap::new(),
            notices: BTreeMap::new(),
            runs: 0,
            join: None,
            prompts: Vec::new(),
            update: Update {
                kind: APPLET.install_kind(running.as_deref()),
                available: None,
                installing: false,
                error: None,
            },
            copied: None,
            label_drafts: HashMap::new(),
            tokens: None,
        };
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
                    self.save_labels();
                    self.page = Page::Main;
                    self.copied = None;
                    self.notices.clear();
                    self.join.take_if(|form| !form.working);
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Config(config) => self.config = config,
            Message::Token(update) => match update {
                TokenUpdate::Init(tokens) => self.tokens = Some(tokens),
                TokenUpdate::Finished => self.tokens = None,
                TokenUpdate::ActivationToken { token, exec } => {
                    open_settings(&exec, token.as_deref());
                }
            },
            Message::Network(event) => return self.network_event(event),
            Message::Scan => return self.scan(),
            Message::Tick => {
                if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::Toggle(fold) => {
                if !self.open.remove(&fold) {
                    self.open.insert(fold);
                } else if let Fold::Interface(device) = &fold {
                    let name = self
                        .overview
                        .as_ref()
                        .and_then(|overview| overview.interface(device))
                        .map(|interface| interface.name.clone());
                    if let Some(name) = name {
                        self.save_label(&name);
                    }
                }
            }
            Message::Page(page) => self.page = page,
            Message::Switch {
                device,
                profile,
                uuid,
            } => {
                self.join = None;
                let target = Target::Device(device.clone());
                return self.run(target, Work::Connect(uuid), |client| async move {
                    client.activate(&profile, Some(&device)).await
                });
            }
            Message::Disconnect(device) => {
                let target = Target::Device(device.clone());
                return self.run(target, Work::TurnOff, |client| async move {
                    client.disconnect(&device).await
                });
            }
            Message::Connect(device) => {
                let target = Target::Device(device.clone());
                return self.run(target, Work::TurnOn, |client| async move {
                    client.connect_device(&device).await
                });
            }
            Message::SetVpn(uuid, on) => return self.set_vpn(uuid, on),
            Message::SetWifi(on) => {
                let radios = cosmic_network_core::Radios {
                    wifi: Some(on),
                    ..Default::default()
                };
                return self.run(Target::Radios, Work::Radios, |client| async move {
                    client.set_radios(radios).await
                });
            }
            Message::SetAirplane(on) => return self.set_airplane(on),
            Message::Done(target, run, result) => self.done(target, run, result),
            Message::Dismiss(target) => {
                self.notices.remove(&target);
            }
            Message::Join(device, network) => return self.start_join(device, *network),
            Message::JoinInput(field, value) => {
                if let Some(form) = &mut self.join {
                    form.set(field, value);
                }
            }
            Message::JoinCheck(check) => {
                if let Some(form) = &mut self.join {
                    form.check_certificate = check;
                }
            }
            Message::JoinShow => {
                if let Some(form) = &mut self.join {
                    form.shown = !form.shown;
                }
            }
            Message::JoinSubmit => {
                let Some(network) = self.join.as_ref().and_then(JoinForm::ready) else {
                    return Task::none();
                };
                if let Some(form) = &mut self.join {
                    form.working = true;
                    form.error = None;
                }
                return self.connect_new(network);
            }
            Message::JoinCancel => self.join = None,
            Message::PromptInput(key, value) => {
                if let Some(form) = self.prompts.first_mut() {
                    form.values.insert(key, value);
                }
            }
            Message::PromptShow => {
                if let Some(form) = self.prompts.first_mut() {
                    form.shown = !form.shown;
                }
            }
            Message::PromptSubmit => return self.answer_prompt(false),
            Message::PromptCancel => return self.answer_prompt(true),
            Message::Copy(text) => {
                self.copied = Some(text.clone());
                let over = text.clone();
                return Task::batch([
                    cosmic::iced::clipboard::write(text),
                    cosmic::task::future(async move {
                        tokio::time::sleep(COPIED).await;
                        Message::CopiedOver(over)
                    }),
                ]);
            }
            Message::CopiedOver(text) => {
                self.copied.take_if(|copied| *copied == text);
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::OpenSettings(page) => return self.open_settings(page),
            Message::SetCheckUpdates(check) => {
                self.save(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.update.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::LabelInput(interface, text) => {
                self.label_drafts.insert(interface, text);
            }
            Message::SaveLabel(interface) => self.save_label(&interface),
            Message::SetShowWifiName(show) => {
                self.save(|config, handler| config.set_show_wifi_name(handler, show));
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
        let mut subscriptions = vec![
            Subscription::run(network::follow).map(Message::Network),
            cosmic::iced::time::every(UPDATE_TICK).map(|_| Message::Tick),
            activation_token_subscription(0).map(Message::Token),
            self.core
                .watch_config::<Config>(APP_ID)
                .map(|update| Message::Config(update.config)),
        ];
        if self.popup.is_some() {
            subscriptions.push(Subscription::run(scans));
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
        let overview = self.overview.as_ref();
        let glyphs = overview.map_or_else(Vec::new, panel::glyphs);
        let wifi_name = overview
            .filter(|_| self.config.show_wifi_name)
            .and_then(panel::wifi_name);
        let button = view::panel::button(&glyphs, wifi_name, &self.core.applet)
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
        let applet = &self.core.applet;
        let tooltip = applet.applet_tooltip(
            button,
            overview.map_or_else(
                || "Network".to_owned(),
                |overview| panel::tooltip(overview, &self.config.interface_labels),
            ),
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

/// One look for networks at once, and then one every now and then.
fn scans() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(true, |first| async move {
        if !first {
            tokio::time::sleep(SCAN).await;
        }
        Some((Message::Scan, false))
    })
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
