//! The applet: what each message does, and the panel button.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::window::Id;
use cosmic::iced::{Limits, Rectangle, Subscription};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_weather_core::{
    Error, Forecast, Location, PrecipitationUnit, ProviderChoice, SpeedUnit, TemperatureUnit,
    Units, UnixTime,
};

use crate::config::{Config, PanelItem, moved};
use crate::data::Services;
use crate::model::{Demo, Model, Page, Section};
use crate::view;

pub const APP_ID: &str = "dev.samuelba.CosmicWeatherApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-weather-applet";
/// How often the applet looks whether a new forecast is due.
const TICK: Duration = Duration::from_secs(60);
/// How long the sky stands still between two frames.
const FRAME: Duration = Duration::from_millis(33);
/// How long typing must pause before the search asks the services.
const SEARCH_PAUSE: Duration = Duration::from_millis(350);
/// How wide the popup is.
pub const POPUP_WIDTH: f32 = 440.0;
/// The popup scrolls beyond this height, so that it fits a small screen too.
const POPUP_MAX_HEIGHT: f32 = 900.0;

pub struct App {
    core: Core,
    popup: Option<Id>,
    config_handler: Option<cosmic_config::Config>,
    services: Arc<Services>,
    pub model: Model,
    /// How many fetches failed in a row.
    failures: u32,
    /// When the next fetch is due.
    next_fetch: UnixTime,
    /// Counts the fetches, so that only the answer to the last one is taken.
    fetch: u64,
    checking_update: bool,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("popup", &self.popup)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    Config(Config),
    Tick,
    Frame,
    Fetched {
        /// Which fetch this answers.
        fetch: u64,
        result: Result<Box<Forecast>, Error>,
    },
    Refresh,
    SelectDay(usize),
    Page(Page),
    Toggle(Section),
    OpenUrl(String),
    /// Shows the next of the saved places, or the one before.
    NextLocation(bool),
    SearchInput(String),
    SearchDue(u64),
    SearchDone(u64, Result<Vec<Location>, Error>),
    AddLocation(usize),
    RemoveLocation(usize),
    /// Moves a saved place up the list, or down.
    MoveLocation(usize, bool),
    SetActive(usize),
    SetProvider(ProviderChoice),
    SetTemperature(TemperatureUnit),
    SetSpeed(SpeedUnit),
    SetPrecipitation(PrecipitationUnit),
    SetTime24h(bool),
    ShowItem(PanelItem, bool),
    /// Moves a panel item towards the start, or the end.
    MoveItem(PanelItem, bool),
    SetChartWind(bool),
    SetChartSunshine(bool),
    SetAnimations(bool),
    SetForecastDays(u8),
    SetRefresh(u32),
    SetCheckUpdates(bool),
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

fn now() -> UnixTime {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            UnixTime::try_from(elapsed.as_secs()).unwrap_or(UnixTime::MAX)
        })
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
        if let Err(error) = set(&mut self.model.config, handler) {
            tracing::warn!(%error, "cannot save the applet's config");
        }
    }

    /// Shows the active place from what is kept of it, and fetches when that is due.
    fn show_active(&mut self) -> Task<Message> {
        let kept = self
            .model
            .location()
            .and_then(|location| self.services.kept(location));
        self.next_fetch = kept.as_ref().map_or(0, |forecast| {
            self.model.config.refresh().after_success(forecast)
        });
        self.failures = 0;
        self.fetch += 1;
        self.model.error = None;
        self.model.loading = false;
        self.model.set_weather(kept);
        self.fetch_if_due()
    }

    fn fetch_if_due(&mut self) -> Task<Message> {
        if self.model.loading || self.model.now < self.next_fetch {
            return Task::none();
        }
        self.fetch()
    }

    fn fetch(&mut self) -> Task<Message> {
        let Some(location) = self.model.location().cloned() else {
            return Task::none();
        };
        self.model.loading = true;
        self.fetch += 1;
        let fetch = self.fetch;
        let services = Arc::clone(&self.services);
        let choice = self.model.config.provider;
        cosmic::task::future(async move {
            let result = blocking(move || services.forecast(&location, choice)).await;
            Message::Fetched {
                fetch,
                result: result.map(Box::new),
            }
        })
    }

    fn fetched(&mut self, fetch: u64, result: Result<Box<Forecast>, Error>) {
        if fetch != self.fetch {
            return;
        }
        self.model.loading = false;
        match result {
            Ok(forecast) => {
                self.failures = 0;
                self.next_fetch = self.model.config.refresh().after_success(&forecast);
                self.model.error = None;
                let selected = self.model.selected_day;
                self.model.set_weather(Some(*forecast));
                self.model.selected_day = selected;
            }
            Err(error) => {
                tracing::info!(%error, "cannot fetch the forecast");
                self.failures += 1;
                self.next_fetch = self
                    .model
                    .config
                    .refresh()
                    .after_failure(self.model.now, self.failures);
                self.model.error = Some(error);
            }
        }
    }

    fn update_due(&self) -> bool {
        if !self.model.config.check_updates || self.model.update.installing || self.checking_update
        {
            return false;
        }
        let checked = self.model.config.last_update_check;
        let last = (checked > 0).then(|| UNIX_EPOCH + Duration::from_secs(checked));
        cosmic_applet_update::due(last, SystemTime::now())
    }

    fn update_checked(&mut self, result: Result<Option<Release>, UpdateError>) {
        self.checking_update = false;
        let checked = u64::try_from(now()).unwrap_or(0);
        self.save(|config, handler| config.set_last_update_check(handler, checked));
        match result {
            Ok(Some(release)) => {
                let version = release.version.to_string();
                if self.model.config.notified_version != version
                    && APPLET.claim_notice(&release.version)
                {
                    notify(
                        &format!("Weather applet {version} is available"),
                        "Open the weather applet to update.",
                    );
                    self.save(|config, handler| config.set_notified_version(handler, version));
                }
                self.model.update.available = Some(release);
            }
            Ok(None) => self.model.update.available = None,
            Err(error) => tracing::info!(%error, "cannot look for a new release"),
        }
    }

    fn search_due(&mut self, generation: u64) -> Task<Message> {
        if generation != self.model.search.generation || !self.model.search.busy {
            return Task::none();
        }
        let query = self.model.search.query.clone();
        let services = Arc::clone(&self.services);
        cosmic::task::future(async move {
            Message::SearchDone(generation, blocking(move || services.search(&query)).await)
        })
    }

    fn add_location(&mut self, index: usize) -> Task<Message> {
        let Some(location) = self.model.search.results.get(index).cloned() else {
            return Task::none();
        };
        let id = location.id();
        let mut locations = self.model.config.locations.clone();
        if locations.iter().all(|other| other.id() != id) {
            if locations.is_empty() {
                let units = Units::of_country(&location.country_code);
                self.save(|config, handler| config.set_units(handler, units));
            }
            locations.push(location);
            self.save(|config, handler| config.set_locations(handler, locations));
        }
        self.save(|config, handler| config.set_active(handler, id));
        self.model.search = self.model.search.cleared();
        self.model.page = Page::Main;
        self.show_active()
    }

    fn remove_location(&mut self, index: usize) -> Task<Message> {
        let mut locations = self.model.config.locations.clone();
        if index >= locations.len() {
            return Task::none();
        }
        let shown = self.model.location().map(Location::id);
        let removed = locations.remove(index);
        self.services.forget(&removed);
        let first = locations.first().map(Location::id).unwrap_or_default();
        self.save(|config, handler| config.set_locations(handler, locations));
        if shown != Some(removed.id()) {
            return Task::none();
        }
        self.save(|config, handler| config.set_active(handler, first));
        self.show_active()
    }

    fn move_location(&mut self, index: usize, up: bool) {
        let Some(entry) = self.model.config.locations.get(index) else {
            return;
        };
        let locations = moved(&self.model.config.locations, entry, up);
        self.save(|config, handler| config.set_locations(handler, locations));
    }

    fn set_active(&mut self, index: usize) -> Task<Message> {
        let Some(id) = self.model.config.locations.get(index).map(Location::id) else {
            return Task::none();
        };
        if self.model.location().map(Location::id).as_ref() == Some(&id) {
            return Task::none();
        }
        self.save(|config, handler| config.set_active(handler, id));
        self.show_active()
    }

    /// The place after the one shown, or the one before it, going round.
    fn neighbour(&self, forward: bool) -> Option<usize> {
        let locations = &self.model.config.locations;
        let shown = self.model.location().map(Location::id)?;
        let index = locations.iter().position(|other| other.id() == shown)?;
        let count = locations.len();
        let step = if forward { 1 } else { count - 1 };
        (count > 1).then_some((index + step) % count)
    }

    #[allow(clippy::too_many_lines)]
    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    self.model.page = Page::Main;
                    self.model.selected_day = None;
                    self.model.search = self.model.search.cleared();
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Config(config) => {
                let shown = self.model.location().map(Location::id);
                let provider = self.model.config.provider;
                self.model.config = config;
                self.model.chart.clear();
                if self.model.location().map(Location::id) != shown {
                    return self.show_active();
                }
                if self.model.config.provider != provider {
                    return self.fetch();
                }
            }
            Message::Tick => {
                self.model.now = now();
                self.model.chart.clear();
                let mut tasks = vec![self.fetch_if_due()];
                if self.update_due() {
                    tasks.push(cosmic::task::message(Message::CheckUpdate));
                }
                return Task::batch(tasks);
            }
            Message::Frame => self.model.scene_time += FRAME.as_secs_f32(),
            Message::Fetched { fetch, result } => self.fetched(fetch, result),
            Message::Refresh => {
                self.model.now = now();
                if !self.model.loading {
                    return self.fetch();
                }
            }
            Message::SelectDay(index) => {
                self.model.selected_day = Some(index);
                self.model.chart.clear();
            }
            Message::Page(page) => self.model.page = page,
            Message::Toggle(section) => {
                if !self.model.open.remove(&section) {
                    self.model.open.insert(section);
                }
            }
            Message::OpenUrl(url) => open_url(&url),
            Message::NextLocation(forward) => {
                if let Some(next) = self.neighbour(forward) {
                    return self.set_active(next);
                }
            }
            Message::SearchInput(query) => {
                let search = &mut self.model.search;
                search.generation += 1;
                search.busy = query.trim().chars().count() >= 2;
                search.answered = false;
                search.error = None;
                if !search.busy {
                    search.results.clear();
                }
                search.query = query;
                let generation = search.generation;
                return cosmic::task::future(async move {
                    tokio::time::sleep(SEARCH_PAUSE).await;
                    Message::SearchDue(generation)
                });
            }
            Message::SearchDue(generation) => return self.search_due(generation),
            Message::SearchDone(generation, result) => {
                let search = &mut self.model.search;
                if generation == search.generation {
                    search.busy = false;
                    search.answered = true;
                    match result {
                        Ok(results) => search.results = results,
                        Err(error) => {
                            search.results.clear();
                            search.error = Some(error.to_string());
                        }
                    }
                }
            }
            Message::AddLocation(index) => return self.add_location(index),
            Message::RemoveLocation(index) => return self.remove_location(index),
            Message::MoveLocation(index, up) => self.move_location(index, up),
            Message::SetActive(index) => return self.set_active(index),
            Message::SetProvider(provider) => {
                if provider != self.model.config.provider {
                    self.save(|config, handler| config.set_provider(handler, provider));
                    return self.fetch();
                }
            }
            Message::SetTemperature(unit) => {
                let units = Units {
                    temperature: unit,
                    ..self.model.config.units
                };
                self.save(|config, handler| config.set_units(handler, units));
                self.model.chart.clear();
            }
            Message::SetSpeed(unit) => {
                let units = Units {
                    speed: unit,
                    ..self.model.config.units
                };
                self.save(|config, handler| config.set_units(handler, units));
                self.model.chart.clear();
            }
            Message::SetPrecipitation(unit) => {
                let units = Units {
                    precipitation: unit,
                    ..self.model.config.units
                };
                self.save(|config, handler| config.set_units(handler, units));
                self.model.chart.clear();
            }
            Message::SetTime24h(on) => {
                self.save(|config, handler| config.set_time_24h(handler, on));
                self.model.chart.clear();
            }
            Message::ShowItem(item, shown) => {
                let items = self.model.config.with_item(item, shown);
                self.save(|config, handler| config.set_panel_items(handler, items));
            }
            Message::MoveItem(item, earlier) => {
                let items = self.model.config.with_item_moved(item, earlier);
                self.save(|config, handler| config.set_panel_items(handler, items));
            }
            Message::SetChartWind(on) => {
                self.save(|config, handler| config.set_chart_wind(handler, on));
                self.model.chart.clear();
            }
            Message::SetChartSunshine(on) => {
                self.save(|config, handler| config.set_chart_sunshine(handler, on));
                self.model.chart.clear();
            }
            Message::SetAnimations(on) => {
                self.save(|config, handler| config.set_animations(handler, on));
            }
            Message::SetForecastDays(days) => {
                self.save(|config, handler| config.set_forecast_days(handler, days));
            }
            Message::SetRefresh(minutes) => {
                self.save(|config, handler| config.set_refresh_minutes(handler, minutes));
                if let (0, Some(forecast)) = (self.failures, &self.model.weather) {
                    self.next_fetch = self.model.config.refresh().after_success(forecast);
                }
            }
            Message::SetCheckUpdates(check) => {
                self.save(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.model.update.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::CheckUpdate => {
                if self.checking_update {
                    return Task::none();
                }
                self.checking_update = true;
                return cosmic::task::future(async {
                    Message::UpdateChecked(APPLET.check().await)
                });
            }
            Message::UpdateChecked(result) => self.update_checked(result),
            Message::InstallUpdate => {
                let Some(release) = self.model.update.available.clone() else {
                    return Task::none();
                };
                self.model.update.installing = true;
                self.model.update.error = None;
                return cosmic::task::future(async move {
                    Message::UpdateInstalled(APPLET.install(release.version).await)
                });
            }
            Message::UpdateInstalled(result) => {
                self.model.update.installing = false;
                match result {
                    Ok(()) => return cosmic::task::message(Message::Restart),
                    Err(error) => self.model.update.error = Some(error.to_string()),
                }
            }
            Message::CheckReplaced => {
                if APPLET.replaced(&self.model.update.kind) {
                    cosmic_applet_update::restart();
                }
            }
            Message::Restart => {
                cosmic_applet_update::restart();
            }
        }
        Task::none()
    }

    fn animating(&self) -> bool {
        self.popup.is_some() && self.model.page == Page::Main && self.model.config.animations
    }
}

/// Runs work that waits for the network or the disk off the event loop.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(Error::Interrupted(error.to_string())))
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
        let mut model = Model::new(config, now());
        model.update.kind = APPLET.install_kind(std::env::current_exe().ok().as_deref());
        model.demo = std::env::var("COSMIC_WEATHER_DEMO")
            .ok()
            .and_then(|demo| Demo::parse(&demo));
        let mut app = Self {
            core,
            popup: None,
            config_handler,
            services: Arc::new(Services::from_env()),
            model,
            failures: 0,
            next_fetch: 0,
            fetch: 0,
            checking_update: false,
        };
        let mut tasks = vec![app.show_active()];
        if app.update_due() {
            tasks.push(cosmic::task::message(Message::CheckUpdate));
        }
        (app, Task::batch(tasks))
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let moved = matches!(message, Message::Frame);
        let task = self.handle(message);
        let visible = self.popup.is_some() && self.model.page == Page::Main;
        let scale = self.core.scale_factor().clamp(1.0, 2.0);
        self.model
            .show_sky(visible, crate::view::SKY_SIZE, scale, moved);
        task
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            cosmic::iced::time::every(TICK).map(|_| Message::Tick),
            self.core
                .watch_config::<Config>(APP_ID)
                .map(|update| Message::Config(update.config)),
        ];
        if self.animating() {
            subscriptions.push(cosmic::iced::time::every(FRAME).map(|_| Message::Frame));
        }
        if matches!(self.model.update.kind, InstallKind::Script { .. }) {
            subscriptions.push(
                cosmic::iced::time::every(cosmic_applet_update::REPLACED_EVERY)
                    .map(|_| Message::CheckReplaced),
            );
        }
        Subscription::batch(subscriptions)
    }

    fn view(&self) -> Element<'_, Message> {
        let open = self.popup;
        let applet = &self.core.applet;
        let button = view::panel::button(&self.model, applet).on_press_with_rectangle(
            move |offset, bounds| {
                if let Some(id) = open {
                    return Message::Surface(destroy_popup(id));
                }
                Message::Surface(app_popup::<App>(
                    |_| cosmic::surface::action::LiveSettings::default(),
                    move |state: &mut App| {
                        let id = Id::unique();
                        state.popup = Some(id);
                        state.model.now = now();
                        let mut settings = state.core.applet.get_popup_settings(
                            state.core.main_window_id().unwrap_or(Id::NONE),
                            id,
                            None,
                            None,
                            None,
                        );
                        settings.positioner.anchor_rect = rect(offset, bounds);
                        settings.positioner.size_limits = popup_limits();
                        settings
                    },
                    Some(Box::new(|state: &App| {
                        Element::from(
                            state
                                .core
                                .applet
                                .popup_container(view::popup(&state.model))
                                .limits(popup_limits()),
                        )
                        .map(cosmic::Action::App)
                    })),
                ))
            },
        );
        let tooltip = applet.applet_tooltip(
            button,
            crate::panel::tooltip(&self.model),
            self.popup.is_some(),
            Message::Surface,
            None,
        );
        applet.autosize_window(tooltip).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn popup_limits() -> Limits {
    Limits::NONE
        .min_width(POPUP_WIDTH)
        .max_width(POPUP_WIDTH)
        .min_height(1.0)
        .max_height(POPUP_MAX_HEIGHT)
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

/// Opens a web page; anything else a forecast might name is refused.
fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        tracing::warn!(url, "not opening a page that is not on the web");
        return;
    }
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

/// Shows a desktop notification without holding up the applet.
fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Weather")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}

/// Starts the applet in the panel.
pub fn run() -> cosmic::iced::Result {
    cosmic::applet::run::<App>(())
}
