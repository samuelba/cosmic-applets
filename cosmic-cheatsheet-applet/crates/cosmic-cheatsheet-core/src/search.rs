//! Finding entries by what they are called or by their keys.
//!
//! A query with a `+`, or a lone modifier, is keys: `Super+Shift` lists every binding that holds
//! at least Super and Shift. Any other query is matched fuzzily against the name, the category,
//! the keys and the command, and entries whose name contains it rank first. A [`Highlighter`]
//! says which letters of a name and which key caps a query matched.

use cosmic_settings_config::shortcuts::Binding;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::model::{Entry, Keys};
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

/// What a query matched in the entries it found: letters of their names and caps of their keys.
pub struct Highlighter {
    query: Query,
    pattern: Pattern,
    /// The text query in lower case, a character for each character.
    needle: Vec<char>,
    /// The key caps the words of a text query name, such as `Super` for `win`.
    words: Vec<String>,
    matcher: Matcher,
    buffer: Vec<char>,
    indices: Vec<u32>,
}

impl std::fmt::Debug for Highlighter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Highlighter")
            .field("query", &self.query)
            .finish_non_exhaustive()
    }
}

impl Highlighter {
    pub fn new(query: &str) -> Self {
        let query = parse(query);
        let text = match &query {
            Query::Text(text) => text.as_str(),
            Query::All | Query::Keys(_) => "",
        };
        Self {
            pattern: Pattern::parse(text, CaseMatching::Ignore, Normalization::Smart),
            needle: lower(text),
            words: text.split_whitespace().map(names::normalize_key).collect(),
            query,
            matcher: Matcher::new(Config::DEFAULT),
            buffer: Vec::new(),
            indices: Vec::new(),
        }
    }

    /// The positions of the characters of the entry's name that the query matched: where the
    /// name holds the query, or fuzzily when nothing else of the entry holds it.
    pub fn name(&mut self, entry: &Entry) -> Vec<usize> {
        if !matches!(self.query, Query::Text(_)) {
            return Vec::new();
        }
        if let Some(start) = find(&lower(&entry.name), &self.needle) {
            return (start..start + self.needle.len()).collect();
        }
        if find(&lower(&haystack(entry)), &self.needle).is_some() {
            return Vec::new();
        }
        self.indices.clear();
        let name = Utf32Str::new(&entry.name, &mut self.buffer);
        if self
            .pattern
            .indices(name, &mut self.matcher, &mut self.indices)
            .is_none()
        {
            return Vec::new();
        }
        let mut lit: Vec<usize> = self.indices.iter().map(|&at| at as usize).collect();
        lit.sort_unstable();
        lit.dedup();
        lit
    }

    /// The keys of the entry to show with it, with their caps the query matched: the keys
    /// with the most of those, the first when none matched. Removed keys are never shown.
    pub fn keys<'e>(&mut self, entry: &'e Entry) -> Option<(&'e Keys, Vec<bool>)> {
        let mut shown: Option<(&Keys, Vec<bool>, usize)> = None;
        for keys in entry.active_keys() {
            let lit = self.caps(keys);
            let count = lit.iter().filter(|&&lit| lit).count();
            if shown.as_ref().is_none_or(|(_, _, best)| count > *best) {
                shown = Some((keys, lit, count));
            }
        }
        shown.map(|(keys, lit, _)| (keys, lit))
    }

    /// For each key cap of `keys`, step after step, whether the query matched it: keys searched
    /// for, a word naming the key, or every letter of the cap in a fuzzy match.
    pub fn caps(&mut self, keys: &Keys) -> Vec<bool> {
        let labels: Vec<&String> = keys.steps.iter().flatten().collect();
        if keys.disabled {
            return vec![false; labels.len()];
        }
        match &self.query {
            Query::All => vec![false; labels.len()],
            Query::Keys(query) => {
                let found = keys
                    .binding
                    .as_ref()
                    .is_some_and(|binding| query.is_subset(binding));
                let wanted = names::key_labels(query);
                labels
                    .iter()
                    .map(|label| found && wanted.contains(label))
                    .collect()
            }
            Query::Text(_) => {
                let spelled = self.spelled(&labels);
                labels
                    .iter()
                    .zip(spelled)
                    .map(|(label, spelled)| {
                        spelled
                            || self
                                .words
                                .iter()
                                .any(|word| word.eq_ignore_ascii_case(label))
                    })
                    .collect()
            }
        }
    }

    /// For each label, whether a fuzzy match of the query over the labels, one after another,
    /// takes every letter of it.
    fn spelled(&mut self, labels: &[&String]) -> Vec<bool> {
        let joined: String = labels.iter().map(|label| label.as_str()).collect();
        self.indices.clear();
        let haystack = Utf32Str::new(&joined, &mut self.buffer);
        if self
            .pattern
            .indices(haystack, &mut self.matcher, &mut self.indices)
            .is_none()
        {
            return vec![false; labels.len()];
        }
        let mut start = 0;
        labels
            .iter()
            .map(|label| {
                let end = start + label.chars().count();
                let spelled =
                    (start..end).all(|at| self.indices.iter().any(|&index| index as usize == at));
                start = end;
                spelled
            })
            .collect()
    }
}

/// Lower case, a character for each character, so positions stay those of the original.
fn lower(text: &str) -> Vec<char> {
    text.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn find(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
