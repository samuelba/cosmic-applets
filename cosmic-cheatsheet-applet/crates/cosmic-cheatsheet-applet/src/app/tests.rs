use std::str::FromStr;

use cosmic::Application as _;
use cosmic::cosmic_config::ConfigGet as _;

use cosmic::iced::keyboard::Modifiers as Held;
use cosmic::iced::keyboard::key::Named;
use cosmic_cheatsheet_core::Modifiers;
use cosmic_cheatsheet_core::action::System;

use super::*;

const DEFAULTS: &str = include_str!("../../../cosmic-cheatsheet-core/tests/fixtures/defaults.ron");
const CUSTOM: &str = include_str!("../../../cosmic-cheatsheet-core/tests/fixtures/custom.ron");
const SYSTEM: &str =
    include_str!("../../../cosmic-cheatsheet-core/tests/fixtures/system_actions.ron");

fn loaded() -> Loaded {
    Loaded {
        defaults: ron::from_str(DEFAULTS).unwrap(),
        custom: ron::from_str(CUSTOM).unwrap(),
        system_actions: ron::from_str(SYSTEM).unwrap(),
    }
}

/// An applet with the fixtures, whose writes go to `dir`.
fn app(dir: &tempfile::TempDir) -> App {
    let mut app = App::with_config(Core::default(), Config::default());
    app.config_handler = Some(
        cosmic_config::Config::with_custom_path(APP_ID, 1, dir.path().join("applet")).unwrap(),
    );
    app.shortcuts_handle = Some(
        cosmic_config::Config::with_custom_path(shortcuts::ID, 1, dir.path().join("shortcuts"))
            .unwrap(),
    );
    app.set_shortcuts(loaded());
    app
}

fn binding(text: &str) -> Binding {
    Binding::from_str(text).unwrap()
}

fn terminal() -> Action {
    Action::System(System::Terminal)
}

fn entry<'a>(app: &'a App, action: &Action) -> &'a Entry {
    app.entry(&Source::Shortcut(action.clone())).unwrap()
}

/// Types `keys` into the draft's field and presses Enter.
fn enter_keys(app: &mut App, keys: &str) {
    let _ = app.update(Message::DraftInput(keys.into()));
    let _ = app.update(Message::SubmitDraft);
}

fn saved_custom(dir: &tempfile::TempDir) -> Shortcuts {
    let handle =
        cosmic_config::Config::with_custom_path(shortcuts::ID, 1, dir.path().join("shortcuts"))
            .unwrap();
    handle.get("custom").unwrap()
}

#[test]
fn hidden_sections_show_only_in_a_search() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let all = app.visible().len();
    app.config.hidden_categories = vec!["system".into()];
    assert!(app.visible().len() < all);
    app.query = "term".into();
    assert!(
        app.visible()
            .iter()
            .any(|&index| app.entries[index].action() == Some(&terminal()))
    );
}

#[test]
fn removed_keys_can_be_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let toggle = Source::Shortcut(Action::ToggleTiling);
    let shows = |app: &App| {
        app.visible()
            .iter()
            .any(|&index| app.entries[index].source == toggle)
    };
    assert!(shows(&app));
    app.config.show_disabled = false;
    assert!(!shows(&app));
}

#[test]
fn typing_searches_and_the_arrows_go_round() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    for c in ["t", "e", "r", "m"] {
        let _ = app.update(Message::Key(
            Key::Character(c.into()),
            Held::empty(),
            Some(c.into()),
        ));
    }
    assert_eq!(app.query, "term");
    let _ = app.update(Message::Key(
        Key::Named(Named::Backspace),
        Held::empty(),
        None,
    ));
    assert_eq!(app.query, "ter");
    let count = app.visible().len();
    let _ = app.update(Message::Key(
        Key::Named(Named::ArrowUp),
        Held::empty(),
        None,
    ));
    assert_eq!(app.highlight, Some(count - 1));
    let _ = app.update(Message::Key(
        Key::Named(Named::ArrowDown),
        Held::empty(),
        None,
    ));
    assert_eq!(app.highlight, Some(0));
    let _ = app.update(Message::Key(Key::Named(Named::Enter), Held::empty(), None));
    assert!(app.unfolded.is_some());
    let _ = app.update(Message::Key(
        Key::Character("x".into()),
        Held::CTRL,
        Some("x".into()),
    ));
    assert_eq!(app.query, "ter");
}

#[test]
fn escape_steps_back_one_thing_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let esc = || Message::Key(Key::Named(Named::Escape), Held::empty(), None);
    app.query = "term".into();
    app.unfolded = Some(Source::Shortcut(terminal()));
    let _ = app.update(esc());
    assert!(app.query.is_empty());
    assert!(app.unfolded.is_some());
    let _ = app.update(esc());
    assert!(app.unfolded.is_none());
    app.page = Page::Notes;
    let _ = app.update(esc());
    assert_eq!(app.page, Page::Settings);
    let _ = app.update(esc());
    assert_eq!(app.page, Page::Main);
}

#[test]
fn keys_typed_in_the_search_find_what_they_do() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    app.highlight = Some(3);
    let _ = app.update(Message::Search("Super+T".into()));
    assert_eq!(app.highlight, None);
    assert!(matches!(app.search_query(), Query::Keys(_)));
    let found = app.visible();
    assert_eq!(app.entries[found[0]].action(), Some(&terminal()));
    let _ = app.update(Message::Next);
    assert_eq!(app.highlight, Some(0));
    let _ = app.update(Message::Submit);
    assert_eq!(app.unfolded, Some(Source::Shortcut(terminal())));
    let _ = app.update(Message::Submit);
    assert_eq!(app.unfolded, None);
}

#[test]
fn typed_keys_are_bound() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), None));
    let _ = app.update(Message::SubmitDraft);
    assert!(app.draft.is_some(), "nothing typed yet");
    let _ = app.update(Message::Key(
        Key::Character("x".into()),
        Held::empty(),
        Some("x".into()),
    ));
    assert_eq!(app.draft.as_ref().unwrap().typed, "x");
    assert!(app.query.is_empty());
    enter_keys(&mut app, "Super+Shift+Return");
    assert!(app.draft.is_none());
    assert_eq!(
        app.loaded.custom.0.get(&binding("Super+Shift+Return")),
        Some(&terminal())
    );
}

#[test]
fn super_alone_is_a_binding() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), None));
    enter_keys(&mut app, "Super");
    let conflict = app.draft.as_ref().unwrap().conflict.clone().unwrap();
    assert_eq!(
        conflict.binding,
        Binding::new(Modifiers::new().logo(), None)
    );
}

#[test]
fn a_draft_ends_with_escape_or_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), None));
    let _ = app.update(Message::Key(Key::Named(Named::Escape), Held::empty(), None));
    assert!(app.draft.is_none());
    let _ = app.update(Message::EnterNewKeys);
    let _ = app.update(Message::CancelDraft);
    assert!(app.draft.is_none());
}

#[test]
fn free_keys_are_bound() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), None));
    enter_keys(&mut app, "super+enter");
    assert!(app.draft.is_none());
    assert!(app.problem.is_none());
    assert_eq!(
        saved_custom(&dir).0.get(&binding("Super+Return")),
        Some(&terminal())
    );
    assert!(entry(&app, &terminal()).modified);
}

#[test]
fn taken_keys_ask_first_and_replace() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let old = binding("Super+t");
    let _ = app.update(Message::Edit(terminal(), Some(old.clone())));
    assert_eq!(app.draft.as_ref().unwrap().typed, "Super+T");
    enter_keys(&mut app, "Super+Q");
    let conflict = app.draft.as_ref().unwrap().conflict.clone().unwrap();
    assert_eq!(conflict.binding, binding("Super+q"));
    let _ = app.update(Message::Replace);
    assert!(app.draft.is_none());
    let custom = saved_custom(&dir);
    assert_eq!(custom.0.get(&binding("Super+q")), Some(&terminal()));
    assert_eq!(custom.0.get(&old), Some(&Action::Disable));
}

#[test]
fn keys_that_need_a_modifier_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), None));
    enter_keys(&mut app, "k");
    let draft = app.draft.as_ref().unwrap();
    assert!(draft.problem.is_some());
    assert!(draft.typed.is_empty());
}

#[test]
fn the_same_keys_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Edit(terminal(), Some(binding("Super+t"))));
    enter_keys(&mut app, "Super+T");
    assert!(app.draft.is_none());
    assert_eq!(app.loaded.custom, loaded().custom);
}

#[test]
fn removed_defaults_can_be_bound_again_and_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let close = binding("Super+q");
    let _ = app.update(Message::Remove(close.clone()));
    assert_eq!(app.loaded.custom.0.get(&close), Some(&Action::Disable));
    let _ = app.update(Message::Restore(Action::Close, close.clone()));
    assert!(!app.loaded.custom.0.contains_key(&close));
    let _ = app.update(Message::Reset(Action::Maximize));
    assert!(!entry(&app, &Action::Maximize).modified);
}

#[test]
fn custom_commands_are_added_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::Page(Page::NewShortcut));
    let _ = app.update(Message::SetNewName("Notes".into()));
    let _ = app.update(Message::SetNewCommand("gnome-text-editor".into()));
    let _ = app.update(Message::SaveNewCommand);
    assert_eq!(app.page, Page::NewShortcut, "no keys yet");
    let _ = app.update(Message::EnterNewKeys);
    enter_keys(&mut app, "Super+Shift+N");
    assert!(app.new_command.keys.is_some());
    let _ = app.update(Message::SaveNewCommand);
    assert_eq!(app.page, Page::Main);
    let spawn = Action::Spawn("gnome-text-editor".into());
    assert_eq!(entry(&app, &spawn).name, "Notes");
    let _ = app.update(Message::Delete(spawn.clone()));
    assert!(app.entry(&Source::Shortcut(spawn)).is_none());
}

#[test]
fn a_problem_saving_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    app.shortcuts_handle = None;
    let _ = app.update(Message::Remove(binding("Super+q")));
    assert!(app.problem.is_some());
    assert_eq!(app.loaded.custom, loaded().custom);
    let _ = app.update(Message::DismissProblem);
    assert!(app.problem.is_none());
}

#[test]
fn notes_are_added_edited_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::EditNote(0));
    let _ = app.update(Message::SetNoteApp(" Firefox ".into()));
    let _ = app.update(Message::SaveNote);
    assert!(app.note_draft.is_some(), "a note needs a title");
    let _ = app.update(Message::SetNoteTitle("Reopen a tab".into()));
    let _ = app.update(Message::SetNoteKeys("Ctrl+Shift+T".into()));
    let _ = app.update(Message::SaveNote);
    assert!(app.note_draft.is_none());
    assert_eq!(app.config.notes[0].app, "Firefox");
    assert!(app.entry(&Source::Note(0)).is_some());
    let _ = app.update(Message::EditNote(1));
    assert_eq!(app.note_draft.as_ref().unwrap().1.app, "Firefox");
    let _ = app.update(Message::CancelNote);
    app.unfolded = Some(Source::Note(0));
    let _ = app.update(Message::DeleteNote(0));
    assert!(app.config.notes.is_empty());
    assert!(app.unfolded.is_none());
}

#[test]
fn sections_are_hidden_and_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let _ = app.update(Message::SetCategoryShown("system".into(), false));
    assert!(app.config.is_hidden("system"));
    let _ = app.update(Message::SetCategoryShown("system".into(), true));
    assert!(!app.config.is_hidden("system"));
    let _ = app.update(Message::SetShowDisabled(false));
    assert!(!app.config.show_disabled);
}

#[test]
fn closing_forgets_what_was_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    let id = Id::unique();
    app.popup = Some(id);
    app.query = "term".into();
    app.page = Page::Settings;
    let _ = app.update(Message::Edit(terminal(), None));
    let _ = app.update(Message::PopupClosed(id));
    assert!(!app.is_open());
    assert!(app.query.is_empty());
    assert!(app.draft.is_none());
    assert_eq!(app.page, Page::Main);
}

#[test]
fn every_page_can_be_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(&dir);
    app.config.notes = vec![Note {
        app: "Firefox".into(),
        title: "Reopen a tab".into(),
        keys: "Ctrl+Shift+T".into(),
    }];
    app.rebuild();
    app.unfolded = Some(Source::Shortcut(Action::ToggleTiling));
    let _ = view::popup(&app);
    app.query = "Super+Ctrl+k".into();
    let _ = view::popup(&app);
    app.unfolded = Some(Source::Note(0));
    let _ = view::popup(&app);
    let _ = app.update(Message::Edit(terminal(), Some(binding("Super+t"))));
    app.unfolded = Some(Source::Shortcut(terminal()));
    let _ = view::popup(&app);
    enter_keys(&mut app, "Super+Q");
    let _ = view::popup(&app);
    let _ = view::overlay(&app);
    for page in [Page::Settings, Page::Notes, Page::NewShortcut] {
        let _ = app.update(Message::Page(page));
        let _ = view::popup(&app);
    }
    let _ = app.update(Message::EditNote(0));
    let _ = view::popup(&app);
}
