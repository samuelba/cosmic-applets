//! Typing to find an item anywhere in the menu.

use crate::menu::{Item, Kind};
use crate::tree::Path;

/// An item that matches what was typed, with the submenus on its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: Path,
    /// The labels of the submenus it is in, outermost first.
    pub trail: Vec<String>,
    pub score: u32,
}

impl Hit {
    /// `System › Update`, for an item in the submenu System.
    pub fn breadcrumb(&self) -> String {
        self.trail.join(" › ")
    }
}

/// How well `query` matches `text`: its letters in order, with more for letters that follow
/// each other or start a word, or none when they are not all there.
pub fn score(query: &str, text: &str) -> Option<u32> {
    let query: Vec<char> = query
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut score: u32 = 0;
    let mut wanted = 0;
    let mut last: Option<usize> = None;
    for (index, c) in text.iter().enumerate() {
        if wanted < query.len() && *c == query[wanted] {
            score += 1;
            if last.is_some_and(|last| last + 1 == index) {
                score += 4;
            }
            if index == 0 || !text[index - 1].is_alphanumeric() {
                score += 6;
            }
            last = Some(index);
            wanted += 1;
        }
    }
    (wanted == query.len()).then(|| {
        // Shorter labels, where more of the label was typed, come first among equals.
        let unmatched = u32::try_from(text.len() - query.len()).unwrap_or(u32::MAX);
        (score * 100).saturating_sub(unmatched.min(99))
    })
}

/// The items that are shown and can be used, best match first. Separators are never found,
/// submenus are.
pub fn find(items: &[Item], query: &str) -> Vec<Hit> {
    fn walk(
        items: &[Item],
        query: &str,
        path: &mut Path,
        trail: &mut Vec<String>,
        out: &mut Vec<Hit>,
    ) {
        for (index, item) in items.iter().enumerate() {
            if item.hidden || item.is_separator() {
                continue;
            }
            path.push(index);
            if let Some(score) = score(query, &item.label) {
                out.push(Hit {
                    path: path.clone(),
                    trail: trail.clone(),
                    score,
                });
            }
            if let Kind::Submenu { items, .. } = &item.kind {
                trail.push(item.label.clone());
                walk(items, query, path, trail, out);
                trail.pop();
            }
            path.pop();
        }
    }
    let mut out = Vec::new();
    walk(items, query, &mut Vec::new(), &mut Vec::new(), &mut out);
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_in_order_match() {
        assert!(score("upd", "Update").is_some());
        assert!(score("UPS", "Update the system").is_some());
        assert!(score("xyz", "Update").is_none());
        assert!(score("dpu", "Update").is_none());
        assert_eq!(score("  ", "anything"), Some(0));
        assert!(score("ts", "the system").unwrap() > score("ts", "tests").unwrap());
        assert!(score("up", "Update").unwrap() > score("up", "Update the system").unwrap());
    }

    #[test]
    fn hits_carry_their_way_and_skip_what_is_hidden() {
        let mut hidden = Item::command("Upload", "x");
        hidden.hidden = true;
        let items = vec![
            Item::command("Terminal", "x"),
            Item::submenu(
                "System",
                vec![
                    Item::command("Update", "x"),
                    Item::separator("Updates"),
                    hidden,
                ],
            ),
            Item::submenu("Up", Vec::new()),
        ];
        let hits = find(&items, "up");
        let found: Vec<(Path, String)> = hits
            .iter()
            .map(|hit| (hit.path.clone(), hit.breadcrumb()))
            .collect();
        assert_eq!(
            found,
            [(vec![2], String::new()), (vec![1, 0], "System".into())]
        );
        assert_eq!(find(&items, "").len(), 4);
    }
}
