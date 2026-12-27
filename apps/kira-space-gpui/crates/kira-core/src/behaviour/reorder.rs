//! The reorder rules of drag and Alt+Up/Down over ids. One row to one row's slot is
//! `kira_ui::tree::move_key`; these two add a block move and a move of a listed subset.

/// Moves `moving` as one block to `to`'s slot: after it when `to` is past the block's first item,
/// else before.
pub fn move_block(ids: &[String], moving: &[String], to: &str) -> Vec<String> {
    let at = |wanted: &dyn Fn(&String) -> bool| ids.iter().position(wanted);
    let first = at(&|id| moving.contains(id));
    let after = first.is_some_and(|first| at(&|id| id == to).is_some_and(|to| to > first));
    move_block_beside(ids, moving, to, after)
}

/// [`move_block`] with the side of `to` named by the caller.
pub fn move_block_beside(ids: &[String], moving: &[String], to: &str, after: bool) -> Vec<String> {
    let block: Vec<&String> = ids.iter().filter(|id| moving.contains(id)).collect();
    if block.is_empty() || moving.iter().any(|id| id == to) || !ids.iter().any(|id| id == to) {
        return ids.to_vec();
    }
    let mut rest: Vec<String> = ids
        .iter()
        .filter(|id| !moving.contains(id))
        .cloned()
        .collect();
    let at = rest.iter().position(|id| id == to).unwrap_or(0) + usize::from(after);
    for (offset, id) in block.into_iter().enumerate() {
        rest.insert(at + offset, id.clone());
    }
    rest
}

/// Puts the listed items in `keys` order at the positions the listed items already hold. A key
/// with no item is skipped.
pub fn place_ordered<T: Clone>(list: &[T], keys: &[String], key_of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut queue = keys
        .iter()
        .filter_map(|k| list.iter().find(|x| key_of(x) == k))
        .cloned();
    let listed: Vec<&str> = keys
        .iter()
        .filter(|k| list.iter().any(|x| key_of(x) == k.as_str()))
        .map(String::as_str)
        .collect();
    list.iter()
        .map(|x| {
            if listed.contains(&key_of(x)) {
                queue.next().unwrap_or_else(|| x.clone())
            } else {
                x.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::place_ordered;
    use crate::ids::id_list as keys;

    #[test]
    fn listed_items_take_the_new_order_at_their_old_slots() {
        let list = keys(&["a", "x", "b", "y", "c"]);
        let out = place_ordered(&list, &keys(&["c", "a", "b"]), |s| s.as_str());
        assert_eq!(out, keys(&["c", "x", "a", "y", "b"]));
    }

    #[test]
    fn unknown_keys_are_skipped() {
        let list = keys(&["a", "b"]);
        let out = place_ordered(&list, &keys(&["b", "gone", "a"]), |s| s.as_str());
        assert_eq!(out, keys(&["b", "a"]));
    }
}
