//! Finding entries by name, fuzzily, and by keys.

mod common;

use common::{entries, keys};
use cosmic_cheatsheet_core::search::{self, Query, parse, parse_binding};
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
