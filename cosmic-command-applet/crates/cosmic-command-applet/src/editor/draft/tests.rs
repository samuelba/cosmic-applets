use super::*;

fn menu() -> Menu {
    let mut menu = Menu {
        items: vec![
            Item::command("Build", "make"),
            Item::submenu(
                "System",
                vec![Item::command("Update", "apt update"), Item::separator("")],
            ),
            Item::open("Home", Open::Path("~".into())),
        ],
    };
    menu.assign_ids();
    menu
}

fn labels(draft: &Draft) -> Vec<String> {
    draft
        .rows()
        .into_iter()
        .map(|(path, item)| format!("{path:?} {}", item.label))
        .collect()
}

fn command(draft: &Draft) -> &Command {
    match &draft.selected_item().unwrap().kind {
        Kind::Command(command) => command,
        other => panic!("not a command: {other:?}"),
    }
}

#[test]
fn starts_on_the_first_item_and_clean() {
    let draft = Draft::new(menu());
    assert_eq!(draft.selected, Some(vec![0]));
    assert!(!draft.dirty());
    assert!(!draft.can_undo());
    assert!(Draft::new(Menu::default()).selected.is_none());
}

#[test]
fn rows_walk_into_submenus() {
    let draft = Draft::new(menu());
    assert_eq!(
        labels(&draft),
        [
            "[0] Build",
            "[1] System",
            "[1, 0] Update",
            "[1, 1] ",
            "[2] Home"
        ]
    );
}

#[test]
fn the_keyboard_steps_through_rows() {
    let mut draft = Draft::new(menu());
    draft.step(true);
    draft.step(true);
    assert_eq!(draft.selected, Some(vec![1, 0]));
    draft.step(false);
    assert_eq!(draft.selected, Some(vec![1]));
    draft.select(None);
    draft.step(false);
    assert_eq!(draft.selected, Some(vec![0]));
    draft.select(Some(vec![2]));
    draft.step(true);
    assert_eq!(draft.selected, Some(vec![2]));
}

#[test]
fn typing_in_one_field_undoes_in_one_step() {
    let mut draft = Draft::new(menu());
    for text in ["B", "Bu", "Bui", "Built"] {
        draft.change(Change::Text(Text::Label, text.into()));
    }
    draft.change(Change::Text(Text::Run, "make all".into()));
    assert!(draft.dirty());
    draft.undo();
    assert_eq!(command(&draft).run, "make");
    assert_eq!(draft.selected_item().unwrap().label, "Built");
    draft.undo();
    assert_eq!(draft.selected_item().unwrap().label, "Build");
    assert!(!draft.dirty());
    assert!(!draft.can_undo());
    draft.redo();
    draft.redo();
    assert_eq!(command(&draft).run, "make all");
    assert!(!draft.can_redo());
}

#[test]
fn a_change_that_changes_nothing_is_not_a_step() {
    let mut draft = Draft::new(menu());
    draft.change(Change::Hidden(false));
    draft.change(Change::Text(Text::Label, "Build".into()));
    assert!(!draft.can_undo());
}

#[test]
fn adding_goes_after_the_selection_or_into_a_submenu() {
    let mut draft = Draft::new(menu());
    draft.add(Choice::Url);
    assert_eq!(draft.selected, Some(vec![1]));
    assert_eq!(draft.selected_item().unwrap().label, "New page");
    draft.select(Some(vec![2]));
    draft.add(Choice::Separator);
    assert_eq!(draft.selected, Some(vec![2, 2]));
    draft.undo();
    draft.undo();
    assert_eq!(draft.menu, menu());
}

#[test]
fn removing_selects_a_neighbour() {
    let mut draft = Draft::new(menu());
    draft.select(Some(vec![1, 1]));
    draft.remove();
    assert_eq!(draft.selected, Some(vec![1, 0]));
    draft.remove();
    assert_eq!(draft.selected, Some(vec![1]));
    draft.select(Some(vec![2]));
    draft.remove();
    assert_eq!(draft.selected, Some(vec![1]));
    draft.select(Some(vec![0]));
    draft.remove();
    draft.remove();
    assert_eq!(draft.selected, None);
    assert!(draft.menu.items.is_empty());
    draft.undo();
    assert_eq!(draft.selected, Some(vec![0]));
}

#[test]
fn moves_keep_the_item_selected() {
    let mut draft = Draft::new(menu());
    draft.shift(true);
    assert_eq!(draft.selected, Some(vec![1]));
    assert_eq!(draft.selected_item().unwrap().label, "Build");
    draft.select(Some(vec![2]));
    draft.shift(false);
    draft.indent();
    assert_eq!(draft.selected, Some(vec![0, 2]));
    draft.outdent();
    assert_eq!(draft.selected, Some(vec![1]));
    draft.duplicate();
    assert_eq!(draft.selected, Some(vec![2]));
    assert_eq!(draft.menu.items[2].label, "Home");
}

#[test]
fn kinds_change_and_keep_their_text() {
    let mut draft = Draft::new(menu());
    draft.change(Change::Kind(Choice::Toggle));
    match &draft.selected_item().unwrap().kind {
        Kind::Toggle(toggle) => assert_eq!(toggle.on, "make"),
        other => panic!("{other:?}"),
    }
    draft.change(Change::Kind(Choice::Copy));
    assert_eq!(
        draft.selected_item().unwrap().kind,
        Kind::Open(Open::Copy("make".into()))
    );
    draft.select(Some(vec![1]));
    draft.change(Change::Kind(Choice::Command));
    assert_eq!(
        Choice::of(&draft.selected_item().unwrap().kind),
        Choice::Submenu
    );
}

#[test]
fn each_choice_has_its_own_name_and_comes_back() {
    for choice in Choice::ALL {
        assert_eq!(Choice::of(&choice.item().kind), choice);
        assert!(!choice.name().is_empty());
        for from in Choice::ALL {
            let kind = choice.convert(&from.item().kind).unwrap();
            assert_eq!(Choice::of(&kind), choice);
        }
    }
}

#[test]
fn command_fields() {
    let mut draft = Draft::new(menu());
    draft.change(Change::Terminal(true));
    draft.change(Change::Hold(true));
    draft.change(Change::Confirm(true));
    draft.change(Change::Notify(Notify::Always));
    draft.change(Change::Outcome(ShowOutcome::Never));
    draft.change(Change::Text(Text::Cwd, "~/src".into()));
    draft.change(Change::Text(Text::Shell, "bash -ic".into()));
    draft.change(Change::Text(Text::Timeout, "1a5".into()));
    let made = command(&draft).clone();
    assert!(made.terminal && made.hold && made.confirm);
    assert_eq!(made.notify, Notify::Always);
    assert_eq!(made.outcome, ShowOutcome::Never);
    assert_eq!(made.cwd.as_deref(), Some("~/src"));
    assert_eq!(made.shell.as_deref(), Some("bash -ic"));
    assert_eq!(made.timeout, Some(15));
    draft.change(Change::Terminal(false));
    draft.change(Change::Text(Text::Cwd, " ".into()));
    draft.change(Change::Text(Text::Shell, String::new()));
    draft.change(Change::Text(Text::Timeout, String::new()));
    draft.change(Change::Text(
        Text::Timeout,
        "99999999999999999999999".into(),
    ));
    let made = command(&draft);
    assert!(!made.hold, "hold goes with the terminal");
    assert_eq!(made.cwd, None);
    assert_eq!(made.shell, None);
    assert_eq!(made.timeout, None);
}

#[test]
fn variables_stay_in_their_rows_while_typed() {
    let mut draft = Draft::new(menu());
    draft.change(Change::AddEnv);
    draft.change(Change::AddEnv);
    assert_eq!(draft.env.len(), 2);
    assert!(command(&draft).env.is_empty());
    draft.change(Change::Text(Text::EnvValue(0), "1".into()));
    draft.change(Change::Text(Text::EnvKey(0), "Z".into()));
    draft.change(Change::Text(Text::EnvKey(1), " A ".into()));
    assert_eq!(draft.env[0], ("Z".into(), "1".into()));
    assert_eq!(draft.env[1].0, "A");
    assert_eq!(command(&draft).env.len(), 2);
    draft.change(Change::RemoveEnv(0));
    assert_eq!(draft.env, [("A".to_owned(), String::new())]);
    assert_eq!(command(&draft).env.keys().collect::<Vec<_>>(), ["A"]);
    draft.select(Some(vec![2]));
    draft.change(Change::AddEnv);
    assert!(draft.env.is_empty(), "only commands have variables");
}

#[test]
fn toggles_and_live_labels() {
    let mut draft = Draft::new(menu());
    draft.add(Choice::Toggle);
    draft.change(Change::Text(Text::On, "on".into()));
    draft.change(Change::Text(Text::Off, "off".into()));
    draft.change(Change::Checked(true));
    draft.change(Change::Text(Text::Check, "test -e x".into()));
    draft.change(Change::Text(Text::CheckEvery, "10".into()));
    draft.change(Change::Labelled(true));
    draft.change(Change::Text(Text::Live, "date".into()));
    draft.change(Change::Text(Text::LiveEvery, String::new()));
    let item = draft.selected_item().unwrap();
    assert_eq!(
        item.kind,
        Kind::Toggle(Toggle {
            on: "on".into(),
            off: "off".into(),
            state: ToggleState::Check {
                command: "test -e x".into(),
                every: 10
            },
        })
    );
    assert_eq!(item.live.as_ref().unwrap().every, 0);
    assert!(
        draft.check().is_ok(),
        "an empty interval is the default one"
    );
    draft.change(Change::Text(Text::CheckEvery, String::new()));
    let saved = draft.to_save();
    let item = &saved.items[1];
    assert_eq!(item.live.as_ref().unwrap().every, DEFAULT_EVERY);
    assert!(
        matches!(&item.kind, Kind::Toggle(Toggle { state: ToggleState::Check { every, .. }, .. }) if *every == DEFAULT_EVERY)
    );
    draft.change(Change::Labelled(false));
    draft.change(Change::Checked(false));
    let item = draft.selected_item().unwrap();
    assert!(item.live.is_none());
    assert!(matches!(&item.kind, Kind::Toggle(toggle) if toggle.state == ToggleState::Remember));
}

#[test]
fn renaming_a_remembered_toggle_keeps_its_id() {
    let mut menu = menu();
    menu.items.push(Item::toggle(
        "VPN",
        Toggle {
            on: "a".into(),
            off: "b".into(),
            state: ToggleState::Remember,
        },
    ));
    menu.assign_ids();
    let mut draft = Draft::new(menu);
    draft.select(Some(vec![3]));
    draft.change(Change::Text(Text::Label, "Work VPN".into()));
    let item = draft.selected_item().unwrap();
    assert_eq!((item.id.as_str(), item.id_given), ("vpn", true));
    draft.select(Some(vec![0]));
    draft.change(Change::Text(Text::Label, "Make".into()));
    assert!(!draft.selected_item().unwrap().id_given);
}

#[test]
fn the_other_fields() {
    let mut draft = Draft::new(menu());
    draft.change(Change::Text(Text::Icon, "~/a.svg".into()));
    assert_eq!(
        draft.selected_item().unwrap().icon,
        Some(Icon::File("~/a.svg".into()))
    );
    draft.change(Change::Icon(Some(Icon::Name("folder".into()))));
    draft.change(Change::Tint(Some(Tint::Warning)));
    draft.change(Change::Text(Text::Tooltip, "Builds it".into()));
    draft.change(Change::Hidden(true));
    let item = draft.selected_item().unwrap();
    assert_eq!(item.icon, Some(Icon::Name("folder".into())));
    assert_eq!(item.tint, Some(Tint::Warning));
    assert_eq!(item.tooltip.as_deref(), Some("Builds it"));
    assert!(item.hidden);
    draft.select(Some(vec![2]));
    draft.change(Change::Text(Text::Target, "~/src".into()));
    assert_eq!(
        draft.selected_item().unwrap().kind,
        Kind::Open(Open::Path("~/src".into()))
    );
    draft.select(Some(vec![1]));
    draft.change(Change::Inline(true));
    assert!(matches!(
        draft.selected_item().unwrap().kind,
        Kind::Submenu { inline: true, .. }
    ));
}

#[test]
fn check_finds_what_the_file_would_refuse() {
    let mut draft = Draft::new(menu());
    assert_eq!(draft.check(), Ok(Vec::new()));
    draft.change(Change::Text(Text::Run, " ".into()));
    assert!(draft.check().unwrap_err().contains("Build"));
}

#[test]
fn saving_reloading_and_replacing() {
    let mut draft = Draft::new(menu());
    draft.change(Change::Hidden(true));
    draft.mark_saved();
    assert!(!draft.dirty());
    draft.select(Some(vec![1, 0]));
    draft.reload(menu());
    assert_eq!(draft.selected, Some(vec![1, 0]));
    assert!(!draft.can_undo());
    draft.replace(Menu::default());
    assert!(draft.dirty());
    assert_eq!(draft.selected, None);
    draft.undo();
    assert_eq!(draft.menu, menu());
}

#[test]
fn seconds_as_fields_show_them() {
    assert_eq!(seconds_text(None), "");
    assert_eq!(seconds_text(Some(0)), "");
    assert_eq!(seconds_text(Some(30)), "30");
}
