//! Edits to the menu by the position of an item: the index in its list, then in each submenu
//! below. Each edit returns where the item it moved ends up, so the editor keeps it selected.

use crate::menu::{Item, Kind};

/// Where an item is: its index at the top, then in each submenu on the way.
pub type Path = Vec<usize>;

pub fn get<'a>(items: &'a [Item], path: &[usize]) -> Option<&'a Item> {
    let (first, rest) = path.split_first()?;
    let item = items.get(*first)?;
    if rest.is_empty() {
        Some(item)
    } else {
        get(item.children()?, rest)
    }
}

pub fn get_mut<'a>(items: &'a mut [Item], path: &[usize]) -> Option<&'a mut Item> {
    let (first, rest) = path.split_first()?;
    let item = items.get_mut(*first)?;
    if rest.is_empty() {
        Some(item)
    } else {
        get_mut(item.children_mut()?, rest)
    }
}

/// The list that holds the item at `path`.
fn list_mut<'a>(items: &'a mut Vec<Item>, path: &[usize]) -> Option<&'a mut Vec<Item>> {
    match path.split_last() {
        Some((_, [])) => Some(items),
        Some((_, parent)) => get_mut(items, parent)?.children_mut(),
        None => None,
    }
}

/// The position of the item with `id`.
pub fn find(items: &[Item], id: &str) -> Option<Path> {
    for (index, item) in items.iter().enumerate() {
        if item.id == id {
            return Some(vec![index]);
        }
        if let Some(mut path) = item.children().and_then(|children| find(children, id)) {
            path.insert(0, index);
            return Some(path);
        }
    }
    None
}

/// Puts `item` after the one at `after`, or into it when that is a submenu, or at the end when
/// nothing is selected.
pub fn insert(items: &mut Vec<Item>, after: Option<&[usize]>, item: Item) -> Path {
    let Some(after) = after.filter(|path| get(items, path).is_some()) else {
        items.push(item);
        return vec![items.len() - 1];
    };
    if let Some(children) = get_mut(items, after).and_then(Item::children_mut) {
        children.push(item);
        let mut path = after.to_vec();
        path.push(children.len() - 1);
        return path;
    }
    let (last, _) = after.split_last().unwrap_or((&0, &[]));
    let Some(list) = list_mut(items, after) else {
        items.push(item);
        return vec![items.len() - 1];
    };
    list.insert(last + 1, item);
    let mut path = after.to_vec();
    if let Some(last) = path.last_mut() {
        *last += 1;
    }
    path
}

pub fn remove(items: &mut Vec<Item>, path: &[usize]) -> Option<Item> {
    let last = *path.last()?;
    let list = list_mut(items, path)?;
    (last < list.len()).then(|| list.remove(last))
}

/// Puts a copy of the item right after it. The copy's ID, and those under it, are left to be
/// made anew.
pub fn duplicate(items: &mut Vec<Item>, path: &[usize]) -> Option<Path> {
    fn forget_ids(item: &mut Item) {
        item.id.clear();
        item.id_given = false;
        if let Some(children) = item.children_mut() {
            children.iter_mut().for_each(forget_ids);
        }
    }
    let mut copy = get(items, path)?.clone();
    forget_ids(&mut copy);
    let last = *path.last()?;
    list_mut(items, path)?.insert(last + 1, copy);
    let mut moved = path.to_vec();
    *moved.last_mut()? += 1;
    Some(moved)
}

/// Swaps the item with the one before it, or after it when `down`.
pub fn shift(items: &mut Vec<Item>, path: &[usize], down: bool) -> Option<Path> {
    let last = *path.last()?;
    let list = list_mut(items, path)?;
    let other = if down {
        last.checked_add(1).filter(|other| *other < list.len())?
    } else {
        last.checked_sub(1)?
    };
    list.swap(last, other);
    let mut moved = path.to_vec();
    *moved.last_mut()? = other;
    Some(moved)
}

/// Moves the item into the submenu right before it, as its last item.
pub fn indent(items: &mut Vec<Item>, path: &[usize]) -> Option<Path> {
    let last = *path.last()?;
    let before = last.checked_sub(1)?;
    let list = list_mut(items, path)?;
    if !matches!(list.get(before)?.kind, Kind::Submenu { .. }) || last >= list.len() {
        return None;
    }
    let item = list.remove(last);
    let children = list.get_mut(before)?.children_mut()?;
    children.push(item);
    let mut moved = path.to_vec();
    *moved.last_mut()? = before;
    moved.push(children.len() - 1);
    Some(moved)
}

/// Moves the item out of its submenu, right after it.
pub fn outdent(items: &mut Vec<Item>, path: &[usize]) -> Option<Path> {
    if path.len() < 2 {
        return None;
    }
    let item = remove(items, path)?;
    let parent = &path[..path.len() - 1];
    let parent_index = *parent.last()?;
    let list = list_mut(items, parent)?;
    list.insert(parent_index + 1, item);
    let mut moved = parent.to_vec();
    *moved.last_mut()? = parent_index + 1;
    Some(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[Item]) -> String {
        items
            .iter()
            .map(|item| match item.children() {
                Some(children) => format!("{}[{}]", item.label, labels(children)),
                None => item.label.clone(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn menu() -> Vec<Item> {
        vec![
            Item::command("a", "x"),
            Item::submenu("S", vec![Item::command("b", "x"), Item::command("c", "x")]),
            Item::command("d", "x"),
        ]
    }

    #[test]
    fn items_are_found_by_position_and_id() {
        let mut items = menu();
        assert_eq!(get(&items, &[1, 1]).unwrap().label, "c");
        assert!(get(&items, &[0, 0]).is_none());
        assert!(get(&items, &[]).is_none());
        get_mut(&mut items, &[1, 0]).unwrap().id = "bee".into();
        assert_eq!(find(&items, "bee"), Some(vec![1, 0]));
        assert_eq!(find(&items, "none"), None);
    }

    #[test]
    fn new_items_go_after_the_selected_one_or_into_its_submenu() {
        let mut items = menu();
        assert_eq!(
            insert(&mut items, Some(&[1, 0]), Item::command("n", "x")),
            [1, 1]
        );
        assert_eq!(
            insert(&mut items, Some(&[1]), Item::command("m", "x")),
            [1, 3]
        );
        assert_eq!(insert(&mut items, None, Item::command("z", "x")), [3]);
        assert_eq!(insert(&mut items, Some(&[0]), Item::command("y", "x")), [1]);
        assert_eq!(
            insert(&mut items, Some(&[9, 9]), Item::command("w", "x")),
            [5]
        );
        assert_eq!(labels(&items), "a y S[b n c m] d z w");
    }

    #[test]
    fn items_move_within_and_between_submenus() {
        let mut items = menu();
        assert_eq!(shift(&mut items, &[1, 1], false), Some(vec![1, 0]));
        assert_eq!(shift(&mut items, &[1, 0], false), None);
        assert_eq!(shift(&mut items, &[2], true), None);
        assert_eq!(labels(&items), "a S[c b] d");
        assert_eq!(indent(&mut items, &[2]), Some(vec![1, 2]));
        assert_eq!(indent(&mut items, &[0]), None);
        assert_eq!(indent(&mut items, &[1, 1]), None);
        assert_eq!(labels(&items), "a S[c b d]");
        assert_eq!(outdent(&mut items, &[1, 0]), Some(vec![2]));
        assert_eq!(outdent(&mut items, &[2]), None);
        assert_eq!(labels(&items), "a S[b d] c");
        assert_eq!(shift(&mut items, &[0], true), Some(vec![1]));
        assert_eq!(labels(&items), "S[b d] a c");
    }

    #[test]
    fn copies_and_removals() {
        let mut items = menu();
        items[1].id = "s".into();
        items[1].id_given = true;
        assert_eq!(duplicate(&mut items, &[1]), Some(vec![2]));
        assert!(items[2].id.is_empty() && !items[2].id_given);
        assert_eq!(labels(&items), "a S[b c] S[b c] d");
        assert_eq!(remove(&mut items, &[2, 1]).unwrap().label, "c");
        assert!(remove(&mut items, &[2, 5]).is_none());
        assert!(remove(&mut items, &[]).is_none());
        assert!(duplicate(&mut items, &[7]).is_none());
        assert_eq!(labels(&items), "a S[b c] S[b] d");
    }
}
