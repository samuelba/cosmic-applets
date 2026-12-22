use cosmic::Application as _;
use cosmic_command_core::{Command, Live, Toggle};

use super::*;

fn command(label: &str, set: impl FnOnce(&mut Command)) -> Item {
    let mut item = Item::command(label, "true");
    if let Kind::Command(command) = &mut item.kind {
        set(command);
    }
    item
}

fn toggle(label: &str, state: ToggleState) -> Item {
    Item::toggle(
        label,
        Toggle {
            on: "true".into(),
            off: "true".into(),
            state,
        },
    )
}

fn menu() -> Menu {
    let mut hidden = Item::command("Secret", "true");
    hidden.hidden = true;
    let mut inline = Item::submenu(
        "Quick",
        vec![Item::open("Copy name", Open::Copy("name".into()))],
    );
    if let Kind::Submenu { inline: folds, .. } = &mut inline.kind {
        *folds = true;
    }
    let mut live = Item::command("Clock", "true");
    live.live = Some(Live {
        command: "date".into(),
        every: 10,
    });
    let mut menu = Menu {
        items: vec![
            Item::command("Build", "make"),
            Item::separator("Tools"),
            Item::submenu(
                "System",
                vec![
                    command("Reboot", |c| c.confirm = true),
                    Item::command("Update", "true"),
                ],
            ),
            hidden,
            inline,
            toggle(
                "VPN",
                ToggleState::Check {
                    command: "true".into(),
                    every: 5,
                },
            ),
            toggle("Lamp", ToggleState::Remember),
            live,
        ],
    };
    menu.assign_ids();
    menu
}

fn app() -> App {
    let mut app = App::with_config(Core::default(), Config::default());
    app.set_menu(menu(), Vec::new());
    app
}

fn open(app: &mut App) {
    app.popup = Some(Id::unique());
}

fn key(app: &mut App, key: Key) {
    let _ = app.update(Message::Key(key, keyboard::Modifiers::empty(), None));
}

fn named(app: &mut App, named: Named) {
    key(app, Key::Named(named));
}

fn typed(app: &mut App, text: &str) {
    let _ = app.update(Message::Key(
        Key::Character(text.into()),
        keyboard::Modifiers::empty(),
        Some(text.to_owned()),
    ));
}

fn ids(app: &App) -> Vec<String> {
    app.rows().into_iter().map(|row| row.id).collect()
}

fn run(id: &str, outcome: Outcome) -> Run {
    Run {
        item_id: id.into(),
        label: id.into(),
        started_ms: 0,
        duration_ms: 100,
        outcome,
        stdout: String::new(),
        stderr: "boom\n".into(),
    }
}

#[test]
fn notices_follow_the_items_choice() {
    assert!(wants_notice(Notify::Error, false, false));
    assert!(!wants_notice(Notify::Error, true, false));
    assert!(wants_notice(Notify::Error, true, true));
    assert!(wants_notice(Notify::Always, true, false));
    assert!(!wants_notice(Notify::Never, false, true));
}

#[test]
fn rows_skip_what_is_hidden_and_separators() {
    let app = app();
    assert_eq!(
        ids(&app),
        ["build", "system", "quick", "vpn", "lamp", "clock"]
    );
}

#[test]
fn the_same_menu_again_keeps_the_highlight() {
    let mut app = app();
    open(&mut app);
    named(&mut app, Named::ArrowDown);
    named(&mut app, Named::ArrowDown);
    assert!(app.is_highlighted("system"));
    app.set_menu(app.menu.clone(), Vec::new());
    assert!(app.is_highlighted("system"));
    let mut changed = app.menu.clone();
    changed.items.remove(0);
    app.set_menu(changed, Vec::new());
    assert!(app.highlight.is_none());
}

#[test]
fn the_keyboard_moves_round_and_into_submenus() {
    let mut app = app();
    open(&mut app);
    named(&mut app, Named::ArrowUp);
    assert!(app.is_highlighted("clock"));
    named(&mut app, Named::ArrowDown);
    assert!(app.is_highlighted("build"));
    named(&mut app, Named::ArrowDown);
    named(&mut app, Named::Enter);
    assert_eq!(app.stack, ["system"]);
    assert_eq!(ids(&app), ["system/reboot", "system/update"]);
    assert!(app.is_highlighted("system/reboot"));
    named(&mut app, Named::Enter);
    assert_eq!(app.ask.as_deref(), Some("system/reboot"));
    named(&mut app, Named::Escape);
    assert!(app.ask.is_none());
    named(&mut app, Named::ArrowLeft);
    assert!(app.stack.is_empty());
    named(&mut app, Named::End);
    assert!(app.is_highlighted("clock"));
    named(&mut app, Named::Home);
    assert!(app.is_highlighted("build"));
}

#[test]
fn inline_submenus_fold_open_in_place() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Activate("quick".into()));
    assert!(app.stack.is_empty());
    assert!(ids(&app).contains(&"quick/copy-name".to_owned()));
    let _ = app.update(Message::Activate("quick/copy-name".into()));
    assert_eq!(app.notes["quick/copy-name"].text, "Copied.");
    let _ = app.update(Message::Activate("quick".into()));
    assert!(!ids(&app).contains(&"quick/copy-name".to_owned()));
}

#[test]
fn typing_finds_items_anywhere() {
    let mut app = app();
    open(&mut app);
    typed(&mut app, "u");
    typed(&mut app, "p");
    assert_eq!(app.query, "up");
    let rows = app.rows();
    assert_eq!(rows[0].id, "system/update");
    assert_eq!(rows[0].trail.as_deref(), Some("System"));
    assert!(app.is_highlighted("system/update"));
    named(&mut app, Named::Backspace);
    assert_eq!(app.query, "u");
    named(&mut app, Named::Escape);
    assert!(app.query.is_empty() && app.highlight.is_none());
    // A space alone does not start a search, and digits pick a row.
    typed(&mut app, " ");
    assert!(app.query.is_empty());
    typed(&mut app, "3");
    assert!(app.unfolded.contains("quick"));
}

#[test]
fn confirmed_commands_run_after_the_question() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Activate("system/reboot".into()));
    assert!(app.running.is_empty());
    let _ = app.update(Message::CancelAsk);
    assert!(app.ask.is_none());
    let _ = app.update(Message::Activate("system/reboot".into()));
    let _ = app.update(Message::Confirm);
    assert!(app.running.contains_key("system/reboot"));
    assert_eq!(app.look(), Look::Running);
    assert!(app.tooltip().contains("1 command runs"));
}

#[test]
fn a_failure_while_closed_marks_the_panel_and_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    app.history_path = Some(dir.path().join("history.jsonl"));
    let _ = app.update(Message::Activate("build".into()));
    let number = app.running["build"].run;
    let _ = app.update(Message::Done(
        "build".into(),
        number,
        Box::new(run("build", Outcome::Exited(2))),
    ));
    assert!(app.running.is_empty());
    assert_eq!(app.look(), Look::Failed);
    let note = &app.notes["build"];
    assert!(note.problem && note.text.starts_with("Failed with 2"));
    assert!(note.run.is_some());
    assert_eq!(history::load(&dir.path().join("history.jsonl")).len(), 1);
    assert!(app.tooltip().contains("build failed"));
    app.popup_opened();
    assert_eq!(app.look(), Look::Idle);
    assert_eq!(app.history.len(), 1);
    app.popup_closed();
    assert!(app.notes.contains_key("build"), "problems stay");
}

#[test]
fn commands_show_their_outcome_as_asked() {
    let mut app = app();
    let mut menu = Menu {
        items: vec![
            command("Quiet", |c| c.outcome = ShowOutcome::Never),
            command("Errors", |c| c.outcome = ShowOutcome::Error),
        ],
    };
    menu.assign_ids();
    app.set_menu(menu, Vec::new());
    for (id, outcome) in [
        ("quiet", Outcome::Exited(1)),
        ("errors", Outcome::Exited(0)),
    ] {
        let _ = app.update(Message::Activate(id.into()));
        let number = app.running[id].run;
        let _ = app.update(Message::Done(id.into(), number, Box::new(run(id, outcome))));
    }
    assert!(app.notes.is_empty());
    assert_eq!(
        app.look(),
        Look::Idle,
        "a hidden failure does not mark the panel"
    );
    let _ = app.update(Message::Activate("errors".into()));
    let number = app.running["errors"].run;
    let _ = app.update(Message::Done(
        "errors".into(),
        number,
        Box::new(run("errors", Outcome::Exited(1))),
    ));
    assert!(app.notes["errors"].problem);
}

#[test]
fn an_older_run_does_not_end_a_newer_one() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Activate("build".into()));
    let first = app.running["build"].run;
    let _ = app.update(Message::Activate("build".into()));
    let _ = app.update(Message::Done(
        "build".into(),
        first,
        Box::new(run("build", Outcome::Cancelled)),
    ));
    assert!(app.running.contains_key("build"));
    assert!(!app.notes.contains_key("build"));
    let _ = app.update(Message::Cancel("build".into()));
    assert!(app.running["build"].cancel.is_none());
}

#[test]
fn a_toggle_that_fails_goes_back() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Switch("vpn".into(), true));
    assert!(app.toggle_state("vpn"));
    let _ = app.update(Message::Checked("vpn".into(), false));
    assert!(
        app.toggle_state("vpn"),
        "a check does not undo a switch that runs"
    );
    let _ = app.update(Message::Switched(
        "vpn".into(),
        true,
        Box::new(run("vpn", Outcome::Exited(1))),
    ));
    assert!(!app.toggle_state("vpn"));
    assert!(app.notes["vpn"].problem);
    let _ = app.update(Message::Checked("vpn".into(), true));
    assert!(app.toggle_state("vpn"));
}

#[test]
fn remembered_toggles_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("toggles.json");
    let mut app = app();
    app.toggles_path = Some(path.clone());
    let _ = app.update(Message::Activate("lamp".into()));
    let _ = app.update(Message::Switched(
        "lamp".into(),
        true,
        Box::new(run("lamp", Outcome::Exited(0))),
    ));
    assert_eq!(toggles::load(&path).get("lamp"), Some(&true));
    let mut again = App::with_config(Core::default(), Config::default());
    again.toggles_path = Some(path);
    again.set_menu(menu(), Vec::new());
    assert!(again.toggle_state("lamp"));
    assert!(!again.toggle_state("vpn"));
}

#[test]
fn live_labels_take_the_labels_place() {
    let mut app = app();
    let clock = app.menu.find("clock").unwrap().clone();
    assert_eq!(app.label(&clock), "Clock");
    let _ = app.update(Message::Labelled("clock".into(), Some("12:00".into())));
    assert_eq!(app.label(&clock), "12:00");
    let _ = app.update(Message::Labelled("clock".into(), None));
    assert_eq!(app.label(&clock), "Clock");
    assert_eq!(app.intervals().into_iter().collect::<Vec<_>>(), [5, 10]);
}

#[test]
fn a_new_menu_forgets_what_is_gone() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Activate("system".into()));
    app.notes.insert(
        "build".into(),
        Note {
            text: "x".into(),
            problem: true,
            run: None,
        },
    );
    let mut smaller = Menu {
        items: vec![Item::command("Other", "true")],
    };
    smaller.assign_ids();
    app.set_menu(smaller, vec!["a warning".into()]);
    assert!(app.stack.is_empty());
    assert!(app.notes.is_empty());
    assert!(!app.warnings_dismissed);
    let _ = app.update(Message::DismissWarnings);
    assert!(app.warnings_dismissed);
}

#[test]
fn the_panel_shows_text_or_a_commands_output() {
    let mut app = app();
    assert_eq!(app.panel_text(), None);
    app.config.panel_text = " Hi ".into();
    assert_eq!(app.panel_text().as_deref(), Some("Hi"));
    app.config.panel_command = "date".into();
    assert_eq!(app.panel_text(), None);
    let _ = app.update(Message::PanelLabelled(Some("12:00".into())));
    assert_eq!(app.panel_text().as_deref(), Some("12:00"));
}

#[test]
fn pages_go_back_where_they_came_from() {
    let mut app = app();
    open(&mut app);
    let _ = app.update(Message::Page(Page::History));
    let _ = app.update(Message::ShowOutput(Box::new(run(
        "build",
        Outcome::Exited(1),
    ))));
    assert_eq!(app.page, Page::Output);
    named(&mut app, Named::Backspace);
    assert_eq!(app.page, Page::History);
    named(&mut app, Named::Escape);
    assert_eq!(app.page, Page::Main);
    let _ = app.update(Message::Page(Page::Settings));
    let _ = app.update(Message::Back);
    assert_eq!(app.page, Page::Main);
}

#[test]
fn the_shortcut_closes_the_overlay_it_opened() {
    let mut app = app();
    app.popup = Some(Id::unique());
    app.overlay = true;
    app.page = Page::Settings;
    let _ = app.update(Message::Shortcut);
    assert!(app.popup.is_none());
    assert!(!app.overlay);
    assert!(matches!(app.page, Page::Main));
    // Opening happens once the surface is made, outside of `update`.
    let _ = app.update(Message::Shortcut);
    assert!(app.popup.is_none());
    let _ = app.update(Message::Ignore);
}

#[test]
fn escape_closes_while_the_shortcut_keys_still_count_as_held() {
    let mut app = app();
    open(&mut app);
    app.overlay = true;
    let _ = app.update(Message::Key(
        Key::Named(Named::Escape),
        keyboard::Modifiers::LOGO,
        None,
    ));
    assert!(!app.is_open());
}
