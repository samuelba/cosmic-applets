//! Finding entries by name, fuzzily, and by keys.

mod common;

use common::{entries, keys, named};
use cosmic_cheatsheet_core::search::{self, Highlighter, Query, parse, parse_binding};
use cosmic_cheatsheet_core::{Entry, Modifiers};

fn names(entries: &[Entry], query: &str) -> Vec<String> {
    search::search(entries, query)
        .into_iter()
        .map(|index| entries[index].name.clone())
        .collect()
}

#[test]
fn queries_are_keys_when_they_hold_a_plus_or_are_a_modifier() {
    assert_eq!(parse("  "), Query::All);
    assert_eq!(parse("term"), Query::Text("term".into()));
    assert_eq!(parse("F12"), Query::Text("F12".into()));
    assert_eq!(parse("win+t"), Query::Keys(keys("Super+t")));
    assert_eq!(parse("Ctrl+Esc"), Query::Keys(keys("Ctrl+Escape")));
    assert_eq!(
        parse("super+"),
        Query::Keys(parse_binding("Super").unwrap())
    );
    let Query::Keys(shift) = parse("Shift") else {
        panic!("Shift is keys")
    };
    assert_eq!(shift.modifiers, Modifiers::new().shift());
    assert_eq!(parse("a+b"), Query::Text("a+b".into()));
    assert_eq!(parse_binding(" + "), None);
}

#[test]
fn an_empty_query_lists_everything_in_order() {
    let entries = entries();
    assert_eq!(
        search::search(&entries, ""),
        (0..entries.len()).collect::<Vec<_>>()
    );
}

#[test]
fn modifiers_list_every_binding_that_holds_them() {
    let entries = entries();
    let found = names(&entries, "Super+Shift");
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.contains(&"Move window left".to_string()));
    assert!(found.contains(&"Move window to workspace 1".to_string()));
    assert!(found.contains(&"Kirie Screenshot".to_string()));
}

#[test]
fn exact_keys_rank_before_longer_bindings() {
    let entries = entries();
    let found = names(&entries, "Super+Escape");
    assert_eq!(found, ["Lock the screen", "Quit the desktop session"]);
    assert_eq!(names(&entries, "win+t"), ["Open a terminal"]);
}

#[test]
fn disabled_bindings_are_not_found_by_keys() {
    let entries = entries();
    assert!(names(&entries, "Super+f").is_empty());
    assert_eq!(names(&entries, "Super+y"), ["Open a terminal"]);
}

#[test]
fn notes_are_found_by_their_keys() {
    let entries = entries();
    assert_eq!(names(&entries, "ctrl+shift+t"), ["Reopen closed tab"]);
    assert_eq!(names(&entries, "Ctrl+Shift+P"), ["Command palette"]);
}

#[test]
fn names_that_contain_the_query_rank_first() {
    let entries = entries();
    assert_eq!(names(&entries, "term"), ["Open a terminal"]);
    assert_eq!(
        names(&entries, "window")[..2],
        ["Focus window left", "Move window left"]
    );
}

#[test]
fn weak_fuzzy_matches_are_dropped() {
    let entries = entries();
    let found = names(&entries, "trmnl");
    assert_eq!(found, ["Open a terminal"]);
}

#[test]
fn fuzzy_queries_find_names() {
    let entries = entries();
    assert_eq!(names(&entries, "trmnl")[0], "Open a terminal");
    assert_eq!(names(&entries, "mx wnd")[0], "Maximize window");
}

#[test]
fn queries_match_commands_keys_and_categories() {
    let entries = entries();
    assert_eq!(names(&entries, "dropshade toggle")[0], "Dropshade");
    assert_eq!(names(&entries, "cosmic-term"), ["Open a terminal"]);
    assert!(names(&entries, "Esc").contains(&"Lock the screen".to_string()));
    assert!(names(&entries, "accessibility").contains(&"Zoom in".to_string()));
    assert_eq!(
        names(&entries, "AudioRaise"),
        ["Increase audio output volume"]
    );
}

#[test]
fn modifier_aliases_find_their_bindings_by_text() {
    let entries = entries();
    let found = names(&entries, "meta");
    assert!(found.contains(&"Open a terminal".to_string()));
    assert!(!found.contains(&"Take a screenshot".to_string()));
    assert!(names(&entries, "control").contains(&"Take a screenshot".to_string()));
}

#[test]
fn nothing_matches_nonsense() {
    assert!(names(&entries(), "zzqqxx").is_empty());
}

#[test]
fn fuzzy_queries_fall_back_to_commands() {
    assert_eq!(names(&entries(), "krcptr"), ["Kirie Screenshot"]);
}

fn lit(highlighter: &mut Highlighter, entry: &Entry) -> String {
    let lit = highlighter.name(entry);
    entry
        .name
        .chars()
        .enumerate()
        .filter(|(at, _)| lit.contains(at))
        .map(|(_, c)| c)
        .collect()
}

#[test]
fn names_light_up_where_they_hold_the_query() {
    let entries = entries();
    let terminal = named(&entries, "Open a terminal");
    assert_eq!(Highlighter::new("TERM").name(terminal), [7, 8, 9, 10]);
    assert_eq!(lit(&mut Highlighter::new("trmnl"), terminal), "trmnl");
}

#[test]
fn names_stay_dark_when_the_query_is_elsewhere() {
    let entries = entries();
    let lock = named(&entries, "Lock the screen");
    assert!(Highlighter::new("esc").name(lock).is_empty());
    assert!(Highlighter::new("").name(lock).is_empty());
    assert!(Highlighter::new("Super+Esc").name(lock).is_empty());
}

#[test]
fn searched_keys_light_up_their_caps() {
    let entries = entries();
    let mut highlighter = Highlighter::new("super+shift");
    let left = named(&entries, "Move window left");
    assert_eq!(highlighter.caps(&left.keys[0]), [true, true, false]);
    let close = named(&entries, "Close window");
    assert!(
        close
            .keys
            .iter()
            .all(|keys| !highlighter.caps(keys).contains(&true))
    );
}

#[test]
fn words_of_the_query_light_up_their_caps() {
    let entries = entries();
    let lock = named(&entries, "Lock the screen");
    assert_eq!(Highlighter::new("esc").caps(&lock.keys[0]), [false, true]);
    assert_eq!(Highlighter::new("win").caps(&lock.keys[0]), [true, false]);
    assert_eq!(Highlighter::new("lock").caps(&lock.keys[0]), [false, false]);
}

#[test]
fn removed_keys_never_light_up() {
    let entries = entries();
    let maximize = named(&entries, "Maximize window");
    let removed = maximize.keys.iter().find(|keys| keys.disabled).unwrap();
    assert!(!Highlighter::new("Super").caps(removed).contains(&true));
}

#[test]
fn caps_light_up_when_the_query_spells_them_out() {
    let entries = entries();
    let terminal = named(&entries, "Open a terminal");
    let super_t = terminal
        .keys
        .iter()
        .find(|keys| keys.steps == [vec!["Super".to_owned(), "T".to_owned()]])
        .unwrap();
    assert_eq!(Highlighter::new("supert").caps(super_t), [true, true]);
    assert_eq!(Highlighter::new("supet").caps(super_t), [false, true]);
    let lock = named(&entries, "Lock the screen");
    assert_eq!(
        Highlighter::new("superesc").caps(&lock.keys[0]),
        [true, true]
    );
    assert_eq!(
        Highlighter::new("supert").caps(&lock.keys[0]),
        [false, false]
    );
}

#[test]
fn rows_show_the_keys_that_matched() {
    let entries = entries();
    let terminal = named(&entries, "Open a terminal");
    let steps = |shown: Option<(&cosmic_cheatsheet_core::Keys, Vec<bool>)>| {
        shown.map(|(keys, lit)| (keys.steps.concat(), lit))
    };
    let super_y = Some((vec!["Super".to_owned(), "Y".to_owned()], vec![true, true]));
    assert_eq!(steps(Highlighter::new("supery").keys(terminal)), super_y);
    assert_eq!(steps(Highlighter::new("Super+Y").keys(terminal)), super_y);
    assert_eq!(
        steps(Highlighter::new("terminal").keys(terminal)),
        Some((vec!["Super".to_owned(), "T".to_owned()], vec![false, false]))
    );
    let maximize = named(&entries, "Maximize window");
    let shown = Highlighter::new("Super").keys(maximize);
    assert!(shown.is_none_or(|(keys, _)| !keys.disabled));
}
