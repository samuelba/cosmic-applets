//! The window that edits the menu: `cosmic-command-applet --edit [file]`. It saves to the menu's
//! file, which the applet reads again by itself.

pub mod draft;
pub mod picker;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::keyboard::{self, Key, Modifiers, key::Named};
use cosmic::iced::{Limits, Size, Subscription, window};
use cosmic::widget::toaster::{self, Toast, ToastId, Toasts};
use cosmic::{Application, ApplicationExt, Element};
use cosmic_command_core::menu::CHECK_TIMEOUT;
use cosmic_command_core::tree::Path;
use cosmic_command_core::{Icon, Item, Kind, Menu, Open, ToggleState, file};
use cosmic_command_runner::apps::{self, App};
use cosmic_command_runner::{Job, Programs, Runner, terminal};

use crate::app::APP_ID;
use crate::config::{self, Config};
use crate::menu_watch;
use draft::{Change, Choice, Draft};
use picker::{IconFile, Picking};

/// How long trying a command may take before it is stopped.
const TRY_TIMEOUT: Duration = Duration::from_secs(30);
/// How many lines of a tried command's output show.
const TRY_LINES: usize = 8;

pub fn run(path: Option<PathBuf>) -> cosmic::iced::Result {
    let settings = Settings::default()
        .size(Size::new(980.0, 700.0))
        .size_limits(Limits::NONE.min_width(640.0).min_height(420.0));
    cosmic::app::run::<Editor>(settings, path)
}

/// What was tried: the item itself, or one of the commands that ask about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trial {
    Item,
    Check,
    Live,
}

/// What a toast last said: what went wrong, or what happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub problem: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    Select(Path),
    ShowAdd(bool),
    Add(Choice),
    Remove,
    Duplicate,
    Shift(bool),
    Indent,
    Outdent,
    Change(Change),
    Undo,
    Redo,
    Save,
    Import,
    Imported(Result<Menu, String>),
    Export,
    Exported(Result<String, String>),
    FileChanged,
    LoadOutside,
    KeepMine,
    Pick(Option<Picking>),
    Query(String),
    Icons(Arc<Vec<IconFile>>),
    Apps(Arc<Vec<App>>),
    PickIcon(String),
    PickApp(String),
    ChooseIconFile,
    Try(Trial),
    Tried(Path, Trial, String),
    Key(Key, Modifiers, bool),
    Closing,
    CloseToast(ToastId),
    UndoImport(ToastId),
    DismissLoadProblem,
    Nothing,
}

pub struct Editor {
    core: Core,
    config: Config,
    path: Option<PathBuf>,
    pub draft: Draft,
    /// What this window last wrote, so its own save is not taken for someone else's change.
    written: Option<String>,
    /// The file changed elsewhere while this window had changes of its own.
    pub outside: bool,
    /// Why the file did not load, so the menu shown is not the one in it.
    pub load_problem: Option<String>,
    pub toasts: Toasts<Message>,
    pub said: Option<Status>,
    pub adding: bool,
    pub picking: Option<Picking>,
    pub query: String,
    pub icons: Option<Arc<Vec<IconFile>>>,
    pub apps: Option<Arc<Vec<App>>>,
    /// What trying showed, for the item at the path.
    pub tried: Option<(Path, Trial, String)>,
    programs: Programs,
}

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Editor")
            .field("path", &self.path)
            .field("selected", &self.draft.selected)
            .field("dirty", &self.draft.dirty())
            .finish_non_exhaustive()
    }
}

impl Editor {
    /// An editor of `menu`, saved to `path`, without a window: for tests and pictures.
    pub fn with_menu(core: Core, menu: Menu, path: Option<PathBuf>) -> Self {
        Self {
            core,
            config: Config::default(),
            path,
            draft: Draft::new(menu),
            written: None,
            outside: false,
            load_problem: None,
            toasts: Toasts::new(Message::CloseToast),
            said: None,
            adding: false,
            picking: None,
            query: String::new(),
            icons: None,
            apps: None,
            tried: None,
            programs: Programs::current(),
        }
    }

    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// What is wrong with the menu, so it cannot be saved.
    pub fn problem(&self) -> Option<String> {
        self.draft.check().err()
    }

    pub fn can_save(&self) -> bool {
        self.path.is_some() && self.draft.dirty() && self.problem().is_none()
    }

    fn say(&mut self, text: impl Into<String>, problem: bool) -> Task<Message> {
        self.toast(text.into(), problem, |toast| toast)
    }

    /// Shows `text` in a toast that goes by itself: later when it is a problem, so there is time
    /// to read it.
    fn toast(
        &mut self,
        text: String,
        problem: bool,
        dress: impl FnOnce(Toast<Message>) -> Toast<Message>,
    ) -> Task<Message> {
        let duration = if problem {
            toaster::Duration::Long
        } else {
            toaster::Duration::Short
        };
        let toast = dress(Toast::new(text.clone()).duration(duration));
        self.said = Some(Status { text, problem });
        self.toasts.push(toast).map(cosmic::Action::App)
    }

    fn runner(&self) -> Runner {
        Runner::new(&self.config.shell, self.programs.clone())
    }

    /// Writes the menu to its file. Says why when it cannot.
    fn save(&mut self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return self.say("There is no file to save to.", true);
        };
        if let Some(problem) = self.problem() {
            return self.say(format!("Not saved: {problem}"), true);
        }
        let text = file::to_text(&self.draft.to_save());
        match file::write(&path, &text) {
            Ok(()) => {
                self.written = Some(text);
                self.draft.mark_saved();
                self.outside = false;
                self.load_problem = None;
                self.say("Saved. The menu shows the changes now.", false)
            }
            Err(error) => self.say(error.to_string(), true),
        }
    }

    /// Reads the file again after it changed: quietly while there is nothing unsaved here, else
    /// it asks.
    fn file_changed(&mut self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Task::none();
        };
        if self.written.as_deref() == Some(text.as_str()) {
            return Task::none();
        }
        if self.draft.dirty() {
            self.outside = true;
            return Task::none();
        }
        match file::parse(&text) {
            Ok(loaded) => {
                self.draft.reload(loaded.menu);
                self.written = Some(text);
                Task::none()
            }
            Err(error) => self.say(format!("The file changed and has a mistake: {error}"), true),
        }
    }

    fn load_outside(&mut self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };
        match file::load(&path) {
            Ok(loaded) => {
                self.draft.reload(loaded.menu);
                self.outside = false;
                self.load_problem = None;
                Task::none()
            }
            Err(error) => self.say(error.to_string(), true),
        }
    }

    fn open_picker(&mut self, picking: Option<Picking>) -> Task<Message> {
        self.picking = picking;
        self.query.clear();
        match picking {
            Some(Picking::Icon) if self.icons.is_none() => cosmic::task::future(async {
                let found = tokio::task::spawn_blocking(picker::theme_icons)
                    .await
                    .unwrap_or_default();
                Message::Icons(Arc::new(found))
            }),
            Some(Picking::App) if self.apps.is_none() => cosmic::task::future(async {
                let found = tokio::task::spawn_blocking(apps::all)
                    .await
                    .unwrap_or_default();
                Message::Apps(Arc::new(found))
            }),
            _ => Task::none(),
        }
    }

    fn try_it(&mut self, trial: Trial) -> Task<Message> {
        let (Some(path), Some(item)) = (self.draft.selected.clone(), self.draft.selected_item())
        else {
            return Task::none();
        };
        let item = item.clone();
        let runner = self.runner();
        let done = {
            let path = path.clone();
            move |text: String| Message::Tried(path.clone(), trial, text)
        };
        let id = if item.id.is_empty() {
            "trial".to_owned()
        } else {
            item.id.clone()
        };
        match (trial, &item.kind) {
            (Trial::Check, Kind::Toggle(toggle)) => {
                let ToggleState::Check { command, .. } = &toggle.state else {
                    return Task::none();
                };
                let command = command.clone();
                self.tried = None;
                cosmic::task::future(async move {
                    let on = runner
                        .check(&id, &command, Duration::from_secs(CHECK_TIMEOUT))
                        .await;
                    done(if on {
                        "On: the check ends with 0.".to_owned()
                    } else {
                        "Off: the check ends with another code, or takes too long.".to_owned()
                    })
                })
            }
            (Trial::Live, _) => {
                let Some(live) = item.live.clone() else {
                    return Task::none();
                };
                cosmic::task::future(async move {
                    let line = runner
                        .line(&id, &live.command, Duration::from_secs(CHECK_TIMEOUT))
                        .await;
                    done(match line {
                        Some(line) => format!("The label reads “{line}”."),
                        None => "It printed nothing, so the label stays as it is.".to_owned(),
                    })
                })
            }
            (Trial::Item, Kind::Command(command)) if command.terminal => {
                let env: Vec<(String, String)> = command.env.clone().into_iter().collect();
                let started = terminal::command(
                    &self.programs,
                    &self.config.terminal,
                    &runner.shell_for(command.shell.as_deref()),
                    &command.run,
                    command.hold,
                    command.cwd.as_deref(),
                    &env,
                )
                .and_then(|terminal| terminal.spawn());
                self.tried = Some((
                    path.clone(),
                    trial,
                    match started {
                        Ok(()) => "It runs in a terminal.".to_owned(),
                        Err(problem) => problem,
                    },
                ));
                Task::none()
            }
            (Trial::Item, Kind::Command(command)) => {
                let job = Job {
                    item_id: id,
                    label: item.label.clone(),
                    run: command.run.clone(),
                    cwd: command.cwd.clone(),
                    shell: command.shell.clone(),
                    env: command.env.clone().into_iter().collect(),
                    timeout: Some(command.timeout.map_or(TRY_TIMEOUT, Duration::from_secs)),
                };
                self.tried = Some((path.clone(), trial, "Running…".to_owned()));
                cosmic::task::future(async move {
                    let run = runner.run(job, None).await;
                    done(tried_text(&run))
                })
            }
            (Trial::Item, Kind::Open(Open::Copy(text))) => {
                self.tried = Some((path, trial, "Copied.".to_owned()));
                cosmic::iced::clipboard::write(text.clone())
            }
            (Trial::Item, Kind::Open(target)) => {
                let text = match cosmic_command_runner::open::open(target) {
                    Ok(()) => "Opened.".to_owned(),
                    Err(problem) => problem,
                };
                self.tried = Some((path, trial, text));
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Closing saves what is not saved yet, as long as there is a file to save it in.
    fn save_before_closing(&mut self) -> Task<Message> {
        if self.draft.dirty() && self.path.is_some() {
            self.save()
        } else {
            Task::none()
        }
    }

    fn key(&mut self, key: &Key, modifiers: Modifiers, free: bool) -> Task<Message> {
        let ctrl = modifiers.control();
        match key {
            Key::Character(c) if ctrl => match c.as_str() {
                "s" => return self.save(),
                "z" if modifiers.shift() => self.draft.redo(),
                "z" => self.draft.undo(),
                "y" => self.draft.redo(),
                "d" => self.draft.duplicate(),
                "q" => {
                    let _ = self.save_before_closing();
                    return cosmic::iced::exit();
                }
                _ => {}
            },
            Key::Named(Named::ArrowUp) if modifiers.alt() => self.draft.shift(false),
            Key::Named(Named::ArrowDown) if modifiers.alt() => self.draft.shift(true),
            Key::Named(Named::ArrowRight) if modifiers.alt() => self.draft.indent(),
            Key::Named(Named::ArrowLeft) if modifiers.alt() => self.draft.outdent(),
            Key::Named(Named::ArrowUp) if free => self.draft.step(false),
            Key::Named(Named::ArrowDown) if free => self.draft.step(true),
            Key::Named(Named::Delete) if free => self.draft.remove(),
            Key::Named(Named::Escape) if self.picking.is_some() => self.picking = None,
            _ => {}
        }
        Task::none()
    }
}

/// What trying a command showed: how it ended, and the last lines it printed.
fn tried_text(run: &cosmic_command_core::Run) -> String {
    let output = [run.stderr.trim_end(), run.stdout.trim_end()]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let lines: Vec<&str> = output.lines().collect();
    let shown = &lines[lines.len().saturating_sub(TRY_LINES)..];
    if shown.is_empty() {
        run.summary()
    } else {
        format!("{}\n{}", run.summary(), shown.join("\n"))
    }
}

impl Application for Editor {
    type Executor = cosmic::executor::Default;
    type Flags = Option<PathBuf>;
    type Message = Message;

    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, path: Self::Flags) -> (Self, Task<Message>) {
        let (_, config) = config::load(APP_ID);
        let path = path.or_else(|| config.menu_path());
        let (menu, load_problem) = match path.as_deref().map(file::load_or_create) {
            Some(Ok(loaded)) => (loaded.menu, None),
            Some(Err(error)) => (
                Menu::default(),
                Some(format!(
                    "{error}. Fix it in a text editor, or start anew here: saving keeps the old file as a .bak."
                )),
            ),
            None => (
                Menu::default(),
                Some("There is no config folder to keep the menu in.".to_owned()),
            ),
        };
        let mut editor = Self::with_menu(core, menu, path);
        editor.config = config;
        editor.load_problem = load_problem;
        editor.written = editor
            .path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok());
        editor.set_header_title("Edit the menu".to_owned());
        let title = match editor.core.main_window_id() {
            Some(id) => editor.set_window_title("Commands: edit the menu".to_owned(), id),
            None => Task::none(),
        };
        (editor, title)
    }

    fn on_close_requested(&self, _id: window::Id) -> Option<Message> {
        Some(Message::Closing)
    }

    fn header_end(&self) -> Vec<Element<'_, Message>> {
        view::header_end(self)
    }

    fn view(&self) -> Element<'_, Message> {
        view::view(self)
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = cosmic::iced::event::listen_with(|event, status, _| match event {
            cosmic::iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key, modifiers, ..
            }) => {
                let free = status == cosmic::iced::event::Status::Ignored;
                (free || modifiers.control() || modifiers.alt())
                    .then_some(Message::Key(key, modifiers, free))
            }
            _ => None,
        });
        let mut subscriptions = vec![keys];
        if let Some(path) = &self.path {
            subscriptions
                .push(menu_watch::subscription(path.clone()).map(|()| Message::FileChanged));
        }
        Subscription::batch(subscriptions)
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Message> {
        let before = self.draft.selected.clone();
        let task = match message {
            Message::Select(path) => {
                self.draft.select(Some(path));
                Task::none()
            }
            Message::ShowAdd(show) => {
                self.adding = show;
                Task::none()
            }
            Message::Add(choice) => {
                self.draft.add(choice);
                self.adding = false;
                self.picking = None;
                Task::none()
            }
            Message::Remove => {
                self.draft.remove();
                Task::none()
            }
            Message::Duplicate => {
                self.draft.duplicate();
                Task::none()
            }
            Message::Shift(down) => {
                self.draft.shift(down);
                Task::none()
            }
            Message::Indent => {
                self.draft.indent();
                Task::none()
            }
            Message::Outdent => {
                self.draft.outdent();
                Task::none()
            }
            Message::Change(change) => {
                self.draft.change(change);
                Task::none()
            }
            Message::Undo => {
                self.draft.undo();
                Task::none()
            }
            Message::Redo => {
                self.draft.redo();
                Task::none()
            }
            Message::Save => self.save(),
            Message::Import => cosmic::task::future(async {
                use cosmic::dialog::file_chooser::{self, FileFilter, open};
                let dialog = open::Dialog::new()
                    .title("Import a menu")
                    .filter(FileFilter::new("Menus").glob("*.toml"));
                match dialog.open_file().await {
                    Ok(response) => {
                        let read = response
                            .url()
                            .to_file_path()
                            .map_err(|()| "Only files on this computer can be imported.".to_owned())
                            .and_then(|path| file::load(&path).map_err(|error| error.to_string()));
                        Message::Imported(read.map(|loaded| loaded.menu))
                    }
                    Err(file_chooser::Error::Cancelled) => Message::Nothing,
                    Err(error) => Message::Imported(Err(error.to_string())),
                }
            }),
            Message::Imported(Ok(menu)) => {
                self.draft.replace(menu);
                self.toast("Imported. Save to use it.".to_owned(), false, |toast| {
                    toast.action("Undo".to_owned(), Message::UndoImport)
                })
            }
            Message::Imported(Err(problem)) | Message::Exported(Err(problem)) => {
                self.say(problem, true)
            }
            Message::Export => {
                let text = file::to_text(&self.draft.to_save());
                cosmic::task::future(async move {
                    use cosmic::dialog::file_chooser::{self, FileFilter, save};
                    let dialog = save::Dialog::new()
                        .title("Export the menu".to_owned())
                        .file_name("menu.toml".to_owned())
                        .filter(FileFilter::new("Menus").glob("*.toml"));
                    match dialog.save_file().await {
                        Ok(response) => {
                            let Some(path) = response.url().and_then(|url| url.to_file_path().ok())
                            else {
                                return Message::Nothing;
                            };
                            Message::Exported(
                                file::write(&path, &text)
                                    .map(|()| path.display().to_string())
                                    .map_err(|error| error.to_string()),
                            )
                        }
                        Err(file_chooser::Error::Cancelled) => Message::Nothing,
                        Err(error) => Message::Exported(Err(error.to_string())),
                    }
                })
            }
            Message::Exported(Ok(path)) => self.say(format!("Exported to {path}."), false),
            Message::FileChanged => self.file_changed(),
            Message::LoadOutside => self.load_outside(),
            Message::KeepMine => {
                self.outside = false;
                Task::none()
            }
            Message::Pick(picking) => self.open_picker(picking),
            Message::Query(query) => {
                self.query = query;
                Task::none()
            }
            Message::Icons(found) => {
                self.icons = Some(found);
                Task::none()
            }
            Message::Apps(found) => {
                self.apps = Some(found);
                Task::none()
            }
            Message::PickIcon(name) => {
                self.draft.change(Change::Icon(Icon::parse(&name)));
                self.picking = None;
                Task::none()
            }
            Message::PickApp(id) => {
                if let Some(item) = self.draft.selected_item()
                    && !matches!(item.kind, Kind::Open(Open::App(_)))
                {
                    self.draft.change(Change::Kind(Choice::App));
                }
                self.draft.change(Change::Text(draft::Text::Target, id));
                self.picking = None;
                Task::none()
            }
            Message::ChooseIconFile => cosmic::task::future(async {
                use cosmic::dialog::file_chooser::{FileFilter, open};
                let dialog = open::Dialog::new()
                    .title("Choose an icon")
                    .filter(FileFilter::new("Images").glob("*.svg").glob("*.png"));
                match dialog.open_file().await {
                    Ok(response) => match response.url().to_file_path() {
                        Ok(path) => Message::PickIcon(path.display().to_string()),
                        Err(()) => Message::Nothing,
                    },
                    Err(_) => Message::Nothing,
                }
            }),
            Message::Try(trial) => self.try_it(trial),
            Message::Tried(path, trial, text) => {
                self.tried = Some((path, trial, text));
                Task::none()
            }
            Message::Key(key, modifiers, free) => self.key(&key, modifiers, free),
            Message::Closing => self.save_before_closing(),
            Message::CloseToast(id) => {
                self.toasts.remove(id);
                Task::none()
            }
            Message::UndoImport(id) => {
                self.toasts.remove(id);
                self.draft.undo();
                Task::none()
            }
            Message::DismissLoadProblem => {
                self.load_problem = None;
                Task::none()
            }
            Message::Nothing => Task::none(),
        };
        if self.draft.selected != before {
            self.picking = None;
        }
        if self
            .tried
            .as_ref()
            .is_some_and(|(path, _, _)| Some(path) != self.draft.selected.as_ref())
        {
            self.tried = None;
        }
        task
    }
}

/// Whether `item` can be tried as it is: a command, or something to open.
pub fn can_try(item: &Item) -> bool {
    match &item.kind {
        Kind::Command(command) => !command.run.trim().is_empty(),
        Kind::Open(Open::Url(text) | Open::Path(text) | Open::App(text) | Open::Copy(text)) => {
            !text.trim().is_empty()
        }
        Kind::Toggle(_) | Kind::Submenu { .. } | Kind::Separator => false,
    }
}

#[cfg(test)]
mod tests;
