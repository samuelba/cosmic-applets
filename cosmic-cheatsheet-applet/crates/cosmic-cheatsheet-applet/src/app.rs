//! The applet: its state, what each message does, and the panel button.

mod keys;

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::keyboard::{self, Key};
use cosmic::iced::window::Id;
use cosmic::iced::{Limits, Rectangle, Subscription};
use cosmic::surface::action::{app_layer_shell, app_popup, destroy_layer_shell, destroy_popup};
use cosmic::{Element, widget};
use cosmic_applet_update::{Applet, InstallKind, Release, UpdateError};
use cosmic_cheatsheet_core::edit::{self, Invalid};
use cosmic_cheatsheet_core::search::{self, Query};
use cosmic_cheatsheet_core::{Action, Binding, Entry, Note, Shortcuts, Source, names};
use semver::Version;

use crate::config::{self, Config};
use crate::desktop::{notify, open_url};
use crate::shortcuts::{self, Loaded, Watched};
use crate::{ipc, view};

pub const APP_ID: &str = "dev.samuelba.CosmicCheatsheetApplet";
/// Which applet the shared updater works for.
pub const APPLET: Applet = Applet::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
pub const PROJECT_URL: &str =
    "https://github.com/samuelba/cosmic-applets/tree/main/cosmic-cheatsheet-applet";
/// How often to see whether the six-hourly look for an update is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);
/// Wider than the panel's usual popups, so names and keys share a line.
pub const POPUP_WIDTH: f32 = 440.0;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
    Notes,
    NewShortcut,
}

/// Where the keys the user presses or types go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A binding of an action: a new one, or one in place of `old`.
    Binding {
        action: Action,
        old: Option<Binding>,
    },
    /// The keys of a new custom command.
    Command,
}

/// Keys being typed for a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub target: Target,
    /// Keys as text, such as `Super+T`.
    pub typed: String,
    /// The keys do something else already, which the user may replace.
    pub conflict: Option<Conflict>,
    pub problem: Option<String>,
}

impl Draft {
    /// A draft for `target`, starting from the keys it changes.
    fn new(target: Target) -> Self {
        let typed = match &target {
            Target::Binding { old: Some(old), .. } => names::key_labels(old).join("+"),
            _ => String::new(),
        };
        Self {
            target,
            typed,
            conflict: None,
            problem: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub binding: Binding,
    /// What the keys do now.
    pub name: String,
}

/// The form of a new custom command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewCommand {
    pub name: String,
    pub command: String,
    pub keys: Option<Binding>,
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
    /// The sheet was opened by `--open`, over the screen, so it has the keyboard.
    overlay: bool,
    pub page: Page,
    config_handler: Option<cosmic_config::Config>,
    pub config: Config,
    shortcuts_handle: Option<cosmic_config::Config>,
    pub loaded: Loaded,
    pub entries: Vec<Entry>,
    pub query: String,
    /// The row the keyboard is on, among the visible ones.
    pub highlight: Option<usize>,
    /// The entry whose bindings are shown to be changed.
    pub unfolded: Option<Source>,
    pub draft: Option<Draft>,
    pub new_command: NewCommand,
    /// The note being edited, by its index: past the end for a new one.
    pub note_draft: Option<(usize, Note)>,
    /// Why the last change could not be saved.
    pub problem: Option<String>,
    pub upgrade: Upgrade,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("popup", &self.popup)
            .field("page", &self.page)
            .field("draft", &self.draft)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    /// Opens the popup under the panel's button, or where the panel puts popups.
    OpenPopup(Option<Rectangle<i32>>),
    TogglePopup,
    /// `--open` asks for the sheet: over the screen, as only that gets the keyboard.
    Shortcut,
    /// A click on the sheet itself, which the overlay around it must not take for one outside.
    Ignore,
    Config(Config),
    Shortcuts(Box<Watched>),
    Key(Key, keyboard::Modifiers, Option<String>),
    /// The keys typed for the draft.
    DraftInput(String),
    /// Enter in the draft's field.
    SubmitDraft,
    Unfold(Source),
    /// The search field's text.
    Search(String),
    /// Enter in the search: unfolds the row the keyboard is on.
    Submit,
    /// Tab in the search: the keyboard goes to the next row.
    Next,
    /// Keys for an action, in place of a binding or beside the others.
    Edit(Action, Option<Binding>),
    Remove(Binding),
    /// Binds a removed default again.
    Restore(Action, Binding),
    Reset(Action),
    Delete(Action),
    Replace,
    CancelDraft,
    DismissProblem,
    Page(Page),
    SetNewName(String),
    SetNewCommand(String),
    EnterNewKeys,
    SaveNewCommand,
    EditNote(usize),
    SetNoteApp(String),
    SetNoteTitle(String),
    SetNoteKeys(String),
    SaveNote,
    DeleteNote(usize),
    CancelNote,
    SetShowDisabled(bool),
    SetCategoryShown(String, bool),
    SetCheckUpdates(bool),
    OpenUrl(String),
    Tick,
    CheckUpdate,
    UpdateChecked(Result<Option<Release>, UpdateError>),
    InstallUpdate,
    UpdateInstalled(Result<(), UpdateError>),
    Restart,
    CheckReplaced,
}

impl App {
    fn save_config<T>(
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

    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    pub fn is_overlay(&self) -> bool {
        self.overlay
    }

    pub fn panel_anchor(&self) -> cosmic::applet::cosmic_panel_config::PanelAnchor {
        self.core.applet.anchor
    }

    fn rebuild(&mut self) {
        self.entries = cosmic_cheatsheet_core::entries(
            &self.loaded.defaults,
            &self.loaded.custom,
            &self.loaded.system_actions,
            &self.config.notes,
        );
        if let Some(Source::Note(index)) = &self.unfolded
            && *index >= self.config.notes.len()
        {
            self.unfolded = None;
        }
    }

    /// Shows these shortcuts, for pictures and tests.
    pub fn set_shortcuts(&mut self, loaded: Loaded) {
        self.loaded = loaded;
        self.rebuild();
    }

    pub fn search_query(&self) -> Query {
        search::parse(&self.query)
    }

    /// The entries listed, by index, in the order shown.
    pub fn visible(&self) -> Vec<usize> {
        let searching = !self.query.trim().is_empty();
        search::search(&self.entries, &self.query)
            .into_iter()
            .filter(|&index| {
                let entry = &self.entries[index];
                (searching || !self.config.is_hidden(&entry.category.key()))
                    && (self.config.show_disabled
                        || entry.active_keys().next().is_some()
                        || entry.action().is_none())
            })
            .collect()
    }

    pub fn entry(&self, source: &Source) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.source == *source)
    }

    /// What the keys do now, by name.
    pub fn bound_to(&self, binding: &Binding) -> Option<String> {
        let action = edit::conflict(&self.loaded.defaults, &self.loaded.custom, binding)?;
        Some(
            self.entry(&Source::Shortcut(action.clone()))
                .map_or_else(|| names::action_name(&action), |entry| entry.name.clone()),
        )
    }

    /// Writes the user's bindings, and shows them at once.
    fn write(&mut self, custom: Shortcuts) {
        match shortcuts::save(self.shortcuts_handle.as_ref(), &custom) {
            Ok(()) => {
                self.loaded.custom = custom;
                self.problem = None;
                self.rebuild();
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    fn start_draft(&mut self, target: Target) -> Task<Message> {
        self.draft = Some(Draft::new(target));
        widget::text_input::focus(view::draft_id())
    }

    /// Takes the keys typed for the draft, unless there are none.
    fn submit_draft(&mut self) {
        let Some(draft) = &self.draft else {
            return;
        };
        if !draft.typed.trim().is_empty() {
            let keys = edit::parse(&draft.typed);
            self.submit(keys);
        }
    }

    fn end_draft(&mut self) {
        self.draft = None;
    }

    /// Takes keys recorded or typed for the draft's target.
    fn submit(&mut self, keys: Result<Binding, Invalid>) {
        let Some(target) = self.draft.as_ref().map(|draft| draft.target.clone()) else {
            return;
        };
        let binding = match keys {
            Ok(binding) => binding,
            Err(invalid) => {
                if let Some(draft) = &mut self.draft {
                    draft.problem = Some(invalid.to_string());
                    draft.typed.clear();
                }
                return;
            }
        };
        match target {
            Target::Command => {
                self.new_command.keys = Some(binding);
                self.end_draft();
            }
            Target::Binding { action, old } => {
                if let Err(invalid) = edit::validate(&binding) {
                    return self.submit(Err(invalid));
                }
                if old.as_ref() == Some(&binding) {
                    return self.end_draft();
                }
                let taken = edit::conflict(&self.loaded.defaults, &self.loaded.custom, &binding);
                match taken {
                    Some(other) if other != action => {
                        let name = self.bound_to(&binding).unwrap_or_default();
                        if let Some(draft) = &mut self.draft {
                            draft.conflict = Some(Conflict { binding, name });
                        }
                    }
                    _ => {
                        self.bind(&action, old.as_ref(), binding);
                        self.end_draft();
                    }
                }
            }
        }
    }

    fn bind(&mut self, action: &Action, old: Option<&Binding>, mut binding: Binding) {
        let (defaults, custom) = (&self.loaded.defaults, &self.loaded.custom);
        let custom = if let Some(old) = old {
            edit::replace(defaults, custom, old, binding, action.clone())
        } else {
            if binding.description.is_none() {
                binding.description = self
                    .entry(&Source::Shortcut(action.clone()))
                    .and_then(Entry::description);
            }
            edit::add(defaults, custom, binding, action.clone())
        };
        self.write(custom);
    }

    fn replace(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        if let (Target::Binding { action, old }, Some(conflict)) = (draft.target, draft.conflict) {
            self.bind(&action, old.as_ref(), conflict.binding);
        }
    }

    fn save_new_command(&mut self) {
        let NewCommand {
            name,
            command,
            keys,
        } = self.new_command.clone();
        let Some(keys) = keys else {
            return;
        };
        if command.trim().is_empty() {
            return;
        }
        let custom = edit::add_command(
            &self.loaded.defaults,
            &self.loaded.custom,
            &name,
            &command,
            keys,
        );
        self.write(custom);
        if self.problem.is_none() {
            self.new_command = NewCommand::default();
            self.page = Page::Main;
        }
        self.end_draft();
    }

    fn save_note(&mut self) {
        let Some((index, note)) = self.note_draft.take() else {
            return;
        };
        let note = Note {
            app: note.app.trim().to_owned(),
            title: note.title.trim().to_owned(),
            keys: note.keys.trim().to_owned(),
        };
        if note.app.is_empty() || note.title.is_empty() {
            self.note_draft = Some((index, note));
            return;
        }
        let notes = self.config.with_note(index, Some(note));
        self.save_config(|config, handler| config.set_notes(handler, notes));
        self.rebuild();
    }

    fn delete_note(&mut self, index: usize) {
        let notes = self.config.with_note(index, None);
        self.save_config(|config, handler| config.set_notes(handler, notes));
        self.note_draft = None;
        self.rebuild();
    }

    fn edit_note(&mut self, index: usize) {
        let note = self
            .config
            .notes
            .get(index)
            .cloned()
            .unwrap_or_else(|| Note {
                app: self
                    .config
                    .notes
                    .last()
                    .map(|note| note.app.clone())
                    .unwrap_or_default(),
                ..Note::default()
            });
        self.note_draft = Some((index, note));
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
        self.end_draft();
        self.popup = None;
        self.overlay = false;
        self.page = Page::Main;
        self.query.clear();
        self.highlight = None;
        self.unfolded = None;
        self.note_draft = None;
    }

    fn popup_opened(&mut self) {
        let loaded = shortcuts::load(self.shortcuts_handle.as_ref());
        self.set_shortcuts(loaded);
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
        self.save_config(|config, handler| config.set_last_update_check(handler, now));
        match result {
            Ok(Some(release)) => {
                let version = release.version.to_string();
                if self.config.notified_version != version && APPLET.claim_notice(&release.version)
                {
                    notify(
                        &format!("Cheat sheet applet {version} is available"),
                        "Open the Cheat sheet applet to update.",
                    );
                    self.save_config(|config, handler| {
                        config.set_notified_version(handler, version)
                    });
                }
                self.upgrade.available = Some(release);
            }
            Ok(None) => self.upgrade.available = None,
            Err(error) => tracing::info!(%error, "cannot look for a new release"),
        }
    }

    /// An applet with these settings, no shortcuts and no config handlers, for pictures and
    /// tests.
    pub fn with_config(core: Core, config: Config) -> Self {
        Self {
            core,
            popup: None,
            overlay: false,
            page: Page::Main,
            config_handler: None,
            config,
            shortcuts_handle: None,
            loaded: Loaded::default(),
            entries: Vec::new(),
            query: String::new(),
            highlight: None,
            unfolded: None,
            draft: None,
            new_command: NewCommand::default(),
            note_draft: None,
            problem: None,
            upgrade: Upgrade {
                kind: InstallKind::Other,
                available: None,
                installing: false,
                error: None,
            },
        }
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
                settings.positioner.size_limits = Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(1.0)
                    .max_height(1080.0);
                settings
            },
            Some(Box::new(|state: &App| {
                Element::from(state.core.applet.popup_container(view::popup(state)))
                    .map(cosmic::Action::App)
            })),
        ))
    }

    /// The shortcut's sheet: a see-through layer over the active screen that takes the
    /// keyboard, with the sheet by the panel. A click beside the sheet closes it.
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
                    namespace: "cosmic-cheatsheet-applet".to_owned(),
                    size: Some((None, None)),
                    // Clear of the panel, so the sheet sits beside it.
                    exclusive_zone: 0,
                    size_limits: Limits::NONE.min_width(1.0).min_height(1.0),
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
        app.shortcuts_handle = shortcuts::handle();
        let running = std::env::current_exe().ok();
        app.upgrade.kind = APPLET.install_kind(running.as_deref());
        let loaded = shortcuts::load(app.shortcuts_handle.as_ref());
        app.set_shortcuts(loaded);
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
                return cosmic::task::message(Self::open_overlay()).chain(focus_search());
            }
            Message::Ignore => {}
            Message::OpenPopup(anchor) => {
                if self.popup.is_none() {
                    return cosmic::task::message(Self::open_popup(anchor)).chain(focus_search());
                }
            }
            Message::Config(config) => {
                self.config = config;
                self.rebuild();
            }
            Message::Shortcuts(watched) => {
                self.loaded.defaults = watched.defaults;
                self.loaded.custom = watched.custom;
                self.loaded.system_actions = shortcuts::system_actions();
                self.rebuild();
            }
            Message::Key(key, modifiers, text) => {
                return self.key(&key, modifiers, text.as_deref());
            }
            Message::DraftInput(typed) => {
                if let Some(draft) = &mut self.draft {
                    draft.typed = typed;
                    draft.problem = None;
                }
            }
            Message::SubmitDraft => self.submit_draft(),
            Message::Unfold(source) => self.toggle_unfolded(source),
            Message::Search(query) => {
                self.query = query;
                self.highlight = None;
            }
            Message::Submit => self.unfold_highlighted(),
            Message::Next => self.highlight_next(),
            Message::Edit(action, old) => {
                return self.start_draft(Target::Binding { action, old });
            }
            Message::Remove(binding) => {
                let custom = edit::remove(&self.loaded.defaults, &self.loaded.custom, &binding);
                self.write(custom);
            }
            Message::Restore(action, binding) => {
                let custom = edit::add(&self.loaded.defaults, &self.loaded.custom, binding, action);
                self.write(custom);
            }
            Message::Reset(action) => {
                let custom = edit::reset(&self.loaded.defaults, &self.loaded.custom, &action);
                self.write(custom);
            }
            Message::Delete(action) => {
                let custom = edit::delete(&self.loaded.defaults, &self.loaded.custom, &action);
                self.write(custom);
                self.unfolded = None;
            }
            Message::Replace => self.replace(),
            Message::CancelDraft => self.end_draft(),
            Message::DismissProblem => self.problem = None,
            Message::Page(page) => {
                self.end_draft();
                self.note_draft = None;
                self.highlight = None;
                let main = page == Page::Main;
                self.page = page;
                if main {
                    return focus_search();
                }
            }
            Message::SetNewName(name) => self.new_command.name = name,
            Message::SetNewCommand(command) => self.new_command.command = command,
            Message::EnterNewKeys => return self.start_draft(Target::Command),
            Message::SaveNewCommand => self.save_new_command(),
            Message::EditNote(index) => self.edit_note(index),
            Message::SetNoteApp(app) => {
                if let Some((_, note)) = &mut self.note_draft {
                    note.app = app;
                }
            }
            Message::SetNoteTitle(title) => {
                if let Some((_, note)) = &mut self.note_draft {
                    note.title = title;
                }
            }
            Message::SetNoteKeys(keys) => {
                if let Some((_, note)) = &mut self.note_draft {
                    note.keys = keys;
                }
            }
            Message::SaveNote => self.save_note(),
            Message::DeleteNote(index) => self.delete_note(index),
            Message::CancelNote => self.note_draft = None,
            Message::SetShowDisabled(show) => {
                self.save_config(|config, handler| config.set_show_disabled(handler, show));
            }
            Message::SetCategoryShown(key, shown) => {
                let hidden = self.config.with_hidden(&key, !shown);
                self.save_config(|config, handler| config.set_hidden_categories(handler, hidden));
            }
            Message::SetCheckUpdates(check) => {
                self.save_config(|config, handler| config.set_check_updates(handler, check));
                if !check {
                    self.upgrade.available = None;
                } else if self.update_due() {
                    return cosmic::task::message(Message::CheckUpdate);
                }
            }
            Message::OpenUrl(url) => open_url(&url),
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
            self.core
                .watch_config::<Watched>(shortcuts::ID)
                .map(|update| Message::Shortcuts(Box::new(update.config))),
            // `cosmic-cheatsheet-applet --open`, from a keyboard shortcut.
            ipc::subscription().map(|()| Message::Shortcut),
        ];
        if self.is_open() {
            subscriptions.push(keys::subscription());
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
        let button = view::panel::button(&self.core.applet).on_press_with_rectangle(
            move |offset, bounds| {
                if open.is_some() {
                    return Message::TogglePopup;
                }
                Message::OpenPopup(Some(rect(offset, bounds)))
            },
        );
        let applet = &self.core.applet;
        let tooltip = applet.applet_tooltip(
            button,
            "Keyboard shortcuts",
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

fn focus_search() -> Task<Message> {
    widget::text_input::focus(view::search_id())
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
