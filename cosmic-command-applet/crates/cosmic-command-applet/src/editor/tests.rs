use cosmic_command_core::Run;
use cosmic_command_core::run::Outcome;

use super::draft::Text;
use super::*;

fn menu() -> Menu {
    let mut menu = Menu {
        items: vec![
            Item::command("Build", "make"),
            Item::open("Home", Open::Path("~".into())),
            Item::open("Name", Open::Copy("Ada".into())),
        ],
    };
    menu.assign_ids();
    menu
}

/// An editor of [`menu`], whose file is in a folder of its own.
fn editor() -> (tempfile::TempDir, Editor) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("menu.toml");
    file::save(&path, &menu()).unwrap();
    let menu = file::load(&path).unwrap().menu;
    let mut editor = Editor::with_menu(Core::default(), menu, Some(path.clone()));
    editor.written = std::fs::read_to_string(&path).ok();
    (dir, editor)
}

fn send(editor: &mut Editor, message: Message) {
    let _ = editor.update(message);
}

fn key(editor: &mut Editor, key: Key, modifiers: Modifiers, free: bool) {
    send(editor, Message::Key(key, modifiers, free));
}

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

fn rename(editor: &mut Editor, label: &str) {
    send(
        editor,
        Message::Change(Change::Text(Text::Label, label.to_owned())),
    );
}

#[test]
fn saving_writes_the_file_and_is_not_taken_for_a_change_elsewhere() {
    let (_dir, mut editor) = editor();
    assert!(!editor.can_save());
    rename(&mut editor, "Make");
    assert!(editor.can_save());
    send(&mut editor, Message::Save);
    assert!(!editor.draft.dirty());
    assert!(!editor.status.as_ref().unwrap().problem);
    let saved = file::load(editor.path().unwrap()).unwrap().menu;
    assert_eq!(saved.items[0].label, "Make");
    send(&mut editor, Message::FileChanged);
    assert!(!editor.outside);
    assert!(!editor.draft.can_undo() || editor.draft.selected.is_some());
}

#[test]
fn a_menu_the_file_would_refuse_is_not_saved() {
    let (_dir, mut editor) = editor();
    send(
        &mut editor,
        Message::Change(Change::Text(Text::Run, String::new())),
    );
    assert!(editor.problem().is_some());
    assert!(!editor.can_save());
    key(&mut editor, ch("s"), Modifiers::CTRL, false);
    let status = editor.status.clone().unwrap();
    assert!(
        status.problem && status.text.starts_with("Not saved"),
        "{status:?}"
    );
    assert!(editor.draft.dirty());
}

#[test]
fn a_change_elsewhere_loads_unless_there_are_changes_here() {
    let (_dir, mut editor) = editor();
    let path = editor.path().unwrap().to_owned();
    let mut other = menu();
    other.items.pop();
    file::save(&path, &other).unwrap();
    send(&mut editor, Message::FileChanged);
    assert_eq!(editor.draft.menu.items.len(), 2);
    assert!(!editor.draft.dirty());

    rename(&mut editor, "Mine");
    file::save(&path, &menu()).unwrap();
    send(&mut editor, Message::FileChanged);
    assert!(editor.outside);
    assert_eq!(editor.draft.menu.items[0].label, "Mine");
    send(&mut editor, Message::KeepMine);
    assert!(!editor.outside);
    send(&mut editor, Message::LoadOutside);
    assert_eq!(editor.draft.menu.items.len(), 3);
    assert!(!editor.draft.dirty());

    std::fs::write(&path, "[[item]\n").unwrap();
    send(&mut editor, Message::FileChanged);
    assert!(editor.status.as_ref().unwrap().problem);
    assert_eq!(editor.draft.menu.items.len(), 3);
}

#[test]
fn keys_edit_the_tree() {
    let (_dir, mut editor) = editor();
    key(
        &mut editor,
        Key::Named(Named::ArrowDown),
        Modifiers::empty(),
        true,
    );
    assert_eq!(editor.draft.selected, Some(vec![1]));
    key(
        &mut editor,
        Key::Named(Named::ArrowDown),
        Modifiers::empty(),
        false,
    );
    assert_eq!(editor.draft.selected, Some(vec![1]), "a field has the keys");
    key(
        &mut editor,
        Key::Named(Named::ArrowUp),
        Modifiers::ALT,
        false,
    );
    assert_eq!(editor.draft.menu.items[0].label, "Home");
    key(
        &mut editor,
        Key::Named(Named::ArrowDown),
        Modifiers::ALT,
        false,
    );
    assert_eq!(editor.draft.menu.items[1].label, "Home");
    key(&mut editor, ch("z"), Modifiers::CTRL, false);
    key(&mut editor, ch("z"), Modifiers::CTRL, false);
    assert_eq!(editor.draft.menu, menu());
    key(
        &mut editor,
        ch("z"),
        Modifiers::CTRL | Modifiers::SHIFT,
        false,
    );
    key(&mut editor, ch("y"), Modifiers::CTRL, false);
    assert_eq!(editor.draft.menu.items[1].label, "Home");
    key(&mut editor, ch("d"), Modifiers::CTRL, false);
    assert_eq!(editor.draft.menu.items.len(), 4);
    key(
        &mut editor,
        Key::Named(Named::Delete),
        Modifiers::empty(),
        true,
    );
    assert_eq!(editor.draft.menu.items.len(), 3);
    send(&mut editor, Message::Add(Choice::Submenu));
    key(
        &mut editor,
        Key::Named(Named::ArrowUp),
        Modifiers::ALT,
        false,
    );
    key(
        &mut editor,
        Key::Named(Named::ArrowUp),
        Modifiers::ALT,
        false,
    );
    send(&mut editor, Message::Select(vec![2]));
    key(
        &mut editor,
        Key::Named(Named::ArrowRight),
        Modifiers::ALT,
        false,
    );
    assert_eq!(editor.draft.selected, Some(vec![1, 0]));
    key(
        &mut editor,
        Key::Named(Named::ArrowLeft),
        Modifiers::ALT,
        false,
    );
    assert_eq!(editor.draft.selected, Some(vec![2]));
}

#[test]
fn the_buttons_do_what_the_keys_do() {
    let (_dir, mut editor) = editor();
    send(&mut editor, Message::ShowAdd(true));
    send(&mut editor, Message::Add(Choice::Url));
    assert!(!editor.adding);
    assert_eq!(editor.draft.selected, Some(vec![1]));
    send(&mut editor, Message::Shift(true));
    send(&mut editor, Message::Duplicate);
    send(&mut editor, Message::Remove);
    send(&mut editor, Message::Indent);
    send(&mut editor, Message::Outdent);
    send(&mut editor, Message::Undo);
    send(&mut editor, Message::Redo);
    assert_eq!(editor.draft.menu.items.len(), 4);
    assert_eq!(editor.draft.menu.items[2].label, "New page");
}

#[test]
fn the_pickers_set_icons_and_applications() {
    let (_dir, mut editor) = editor();
    send(
        &mut editor,
        Message::Icons(Arc::new(vec![IconFile {
            name: "folder".into(),
            path: "/icons/folder.svg".into(),
        }])),
    );
    send(&mut editor, Message::Pick(Some(Picking::Icon)));
    assert_eq!(editor.picking, Some(Picking::Icon));
    send(&mut editor, Message::Query("fol".into()));
    key(
        &mut editor,
        Key::Named(Named::Escape),
        Modifiers::empty(),
        true,
    );
    assert_eq!(editor.picking, None);
    send(&mut editor, Message::Pick(Some(Picking::Icon)));
    assert!(editor.query.is_empty());
    send(&mut editor, Message::PickIcon("folder-symbolic".into()));
    assert_eq!(editor.picking, None);
    assert_eq!(
        editor.draft.selected_item().unwrap().icon,
        Some(Icon::Name("folder-symbolic".into()))
    );
    send(&mut editor, Message::PickIcon(String::new()));
    assert_eq!(editor.draft.selected_item().unwrap().icon, None);

    send(&mut editor, Message::Apps(Arc::new(Vec::new())));
    send(&mut editor, Message::Pick(Some(Picking::App)));
    send(&mut editor, Message::PickApp("firefox".into()));
    assert_eq!(
        editor.draft.selected_item().unwrap().kind,
        Kind::Open(Open::App("firefox".into()))
    );
}

#[test]
fn another_selection_closes_the_picker_and_what_was_tried() {
    let (_dir, mut editor) = editor();
    send(&mut editor, Message::Select(vec![2]));
    send(&mut editor, Message::Try(Trial::Item));
    assert_eq!(editor.tried.as_ref().unwrap().2, "Copied.");
    send(&mut editor, Message::Pick(Some(Picking::Icon)));
    send(&mut editor, Message::Select(vec![0]));
    assert!(editor.tried.is_none());
    assert!(editor.picking.is_none());
    send(
        &mut editor,
        Message::Tried(vec![0], Trial::Check, "On".into()),
    );
    assert!(editor.tried.is_some());
}

#[test]
fn closing_saves_what_is_unsaved() {
    let (_dir, mut editor) = editor();
    rename(&mut editor, "Closed");
    assert!(editor.on_close_requested(window::Id::unique()).is_some());
    send(&mut editor, Message::Closing);
    let saved = file::load(editor.path().unwrap()).unwrap().menu;
    assert_eq!(saved.items[0].label, "Closed");
}

#[test]
fn ctrl_q_saves_and_closes() {
    let (_dir, mut editor) = editor();
    rename(&mut editor, "Quit");
    key(&mut editor, ch("q"), Modifiers::CTRL, false);
    let saved = file::load(editor.path().unwrap()).unwrap().menu;
    assert_eq!(saved.items[0].label, "Quit");
    assert!(!editor.draft.dirty());
}

#[test]
fn importing_can_be_undone() {
    let (_dir, mut editor) = editor();
    send(&mut editor, Message::Imported(Ok(Menu::default())));
    assert!(editor.draft.menu.items.is_empty());
    assert!(!editor.status.as_ref().unwrap().problem);
    send(&mut editor, Message::Undo);
    assert_eq!(editor.draft.menu.items.len(), 3);
    send(&mut editor, Message::Exported(Err("no".into())));
    assert!(editor.status.as_ref().unwrap().problem);
    send(&mut editor, Message::DismissStatus);
    assert!(editor.status.is_none());
    send(&mut editor, Message::Exported(Ok("/tmp/menu.toml".into())));
    assert!(
        editor
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("/tmp/menu.toml")
    );
    send(&mut editor, Message::Nothing);
}

#[test]
fn without_a_file_nothing_saves() {
    let mut editor = Editor::with_menu(Core::default(), menu(), None);
    rename(&mut editor, "Lost");
    assert!(!editor.can_save());
    send(&mut editor, Message::Save);
    assert!(editor.status.as_ref().unwrap().problem);
    send(&mut editor, Message::FileChanged);
    send(&mut editor, Message::LoadOutside);
}

#[test]
fn what_can_be_tried() {
    let mut item = Item::command("A", " ");
    assert!(!can_try(&item));
    item.kind = Kind::Open(Open::Url("https://example.org".into()));
    assert!(can_try(&item));
    assert!(!can_try(&Item::separator("")));
    assert!(!can_try(&Item::submenu("S", Vec::new())));
}

#[test]
fn a_tried_command_shows_how_it_ended_and_its_last_lines() {
    let mut run = Run {
        item_id: "a".into(),
        label: "A".into(),
        started_ms: 0,
        duration_ms: 400,
        outcome: Outcome::Exited(0),
        stdout: String::new(),
        stderr: String::new(),
    };
    assert_eq!(tried_text(&run), run.summary());
    run.stdout = (1..=20).map(|n| n.to_string() + "\n").collect();
    run.stderr = "warning\n".into();
    let text = tried_text(&run);
    assert!(text.starts_with(&run.summary()));
    assert!(text.ends_with("\n20"));
    assert_eq!(text.lines().count(), 1 + TRY_LINES);
}
