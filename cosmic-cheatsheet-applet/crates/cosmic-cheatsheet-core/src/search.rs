//! Finding entries by what they are called or by their keys.
//!
//! A query with a `+`, or a lone modifier, is keys: `Super+Shift` lists every binding that holds
//! at least Super and Shift. Any other query is matched fuzzily against the name, the category,
//! the keys and the command, and entries whose name contains it rank first.

use cosmic_settings_config::shortcuts::Binding;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::model::Entry;
use crate::names;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    All,
    Keys(Binding),
    Text(String),
}

/// Parses typed keys such as `win+shift+t` or `Ctrl+Esc`. The key is optional.
pub fn parse_binding(text: &str) -> Option<Binding> {
    let keys: Vec<String> = text
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(|key| names::modifier(key).map_or_else(|| names::key_name(key), str::to_string))
        .collect();
    if keys.is_empty() {
        return None;
    }
    Binding::from_str_partial(&keys.join("+")).ok()
}

pub fn parse(query: &str) -> Query {
    let query = query.trim();
    if query.is_empty() {
        return Query::All;
    }
    if (query.contains('+') || names::modifier(query).is_some())
        && let Some(binding) = parse_binding(query)
    {
        return Query::Keys(binding);
    }
    Query::Text(query.to_string())
}

/// The indices of the entries a query finds, best first.
pub fn search(entries: &[Entry], query: &str) -> Vec<usize> {
    match parse(query) {
        Query::All => (0..entries.len()).collect(),
        Query::Keys(binding) => by_keys(entries, &binding),
        Query::Text(text) => by_text(entries, &text),
    }
}

fn extra_keys(query: &Binding, binding: &Binding) -> usize {
    let held = |b: &Binding| {
        [
            b.modifiers.logo,
            b.modifiers.ctrl,
            b.modifiers.alt,
            b.modifiers.shift,
        ]
        .into_iter()
        .filter(|held| *held)
        .count()
            + usize::from(b.key.is_some())
    };
    held(binding) - held(query)
}

fn by_keys(entries: &[Entry], query: &Binding) -> Vec<usize> {
    let mut found: Vec<(usize, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            entry
                .active_keys()
                .filter_map(|keys| keys.binding.as_ref())
                .filter(|binding| query.is_subset(binding))
                .map(|binding| extra_keys(query, binding))
                .min()
                .map(|extra| (extra, index))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, index)| index).collect()
}

fn haystack(entry: &Entry) -> String {
    let mut text = format!("{} {}", entry.name, entry.category.title());
    for keys in entry.active_keys() {
        text.push(' ');
        text.push_str(&keys.text());
        for step in &keys.steps {
            text.push(' ');
            text.push_str(&step.join(" "));
        }
    }
    let held = |pick: fn(&Binding) -> bool| {
        entry
            .active_keys()
            .filter_map(|keys| keys.binding.as_ref())
            .any(pick)
    };
    if held(|b| b.modifiers.logo) {
        text.push_str(" Win Meta Logo");
    }
    if held(|b| b.modifiers.ctrl) {
        text.push_str(" Control");
    }
    if let Some(command) = &entry.command {
        text.push(' ');
        text.push_str(command);
    }
    text
}

fn by_text(entries: &[Entry], text: &str) -> Vec<usize> {
    let pattern = Pattern::parse(text, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let needle = text.to_lowercase();
    let mut buffer = Vec::new();
    let mut found: Vec<(Tier, std::cmp::Reverse<u32>, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let haystack = haystack(entry);
            let score = pattern.score(Utf32Str::new(&haystack, &mut buffer), &mut matcher)?;
            let tier = if entry.name.to_lowercase().contains(&needle) {
                Tier::Name
            } else if haystack.to_lowercase().contains(&needle) {
                Tier::Anywhere
            } else if let Some(name) =
                pattern.score(Utf32Str::new(&entry.name, &mut buffer), &mut matcher)
            {
                return Some((Tier::FuzzyName, std::cmp::Reverse(name), index));
            } else {
                Tier::FuzzyAnywhere
            };
            Some((tier, std::cmp::Reverse(score), index))
        })
        .collect();
    found.sort_unstable();
    let Some(&(best_tier, std::cmp::Reverse(best), _)) = found.first() else {
        return Vec::new();
    };
    found
        .into_iter()
        .filter(|(tier, std::cmp::Reverse(score), _)| match best_tier {
            Tier::Name | Tier::Anywhere => *tier <= Tier::Anywhere,
            Tier::FuzzyName => *tier == Tier::FuzzyName && *score * 2 >= best,
            Tier::FuzzyAnywhere => *score * 2 >= best,
        })
        .map(|(.., index)| index)
        .collect()
}

/// How well an entry matches a text query, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Name,
    Anywhere,
    FuzzyName,
    FuzzyAnywhere,
}
