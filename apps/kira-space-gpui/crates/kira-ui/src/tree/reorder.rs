//! Reorder arithmetic of drag and Alt+Up/Down, apart from any element.

/// `keys` after `from` takes the slot of `to`; the rows between shift by one. Unknown keys leave
/// the order as it is.
pub fn move_key<T: Clone + PartialEq>(keys: &[T], from: &T, to: &T) -> Vec<T> {
    let (Some(a), Some(b)) = (
        keys.iter().position(|k| k == from),
        keys.iter().position(|k| k == to),
    ) else {
        return keys.to_vec();
    };
    let mut out = keys.to_vec();
    let item = out.remove(a);
    out.insert(b, item);
    out
}

/// The gap a pointer at `y` (from the list top, after `scroll`) drops into: 0 is before the first
/// row, `count` after the last. Rows are `row_height` tall.
pub fn drop_slot(y: f32, scroll: f32, row_height: f32, count: usize) -> usize {
    if row_height <= 0.0 {
        return 0;
    }
    let rows = (y + scroll) / row_height;
    (rows.max(0.0).round() as usize).min(count)
}

/// Final index of the row dragged from `from` and dropped into gap `slot`.
pub fn landing(from: usize, slot: usize) -> usize {
    if slot > from { slot - 1 } else { slot }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_row_takes_the_target_slot() {
        let keys = ["a", "b", "c", "d"];
        assert_eq!(move_key(&keys, &"a", &"c"), ["b", "c", "a", "d"]);
        assert_eq!(move_key(&keys, &"d", &"b"), ["a", "d", "b", "c"]);
        assert_eq!(move_key(&keys, &"a", &"x"), keys);
    }

    #[test]
    fn gaps_round_to_the_nearest_edge_and_clamp() {
        assert_eq!(drop_slot(13.0, 0.0, 28.0, 5), 0);
        assert_eq!(drop_slot(15.0, 0.0, 28.0, 5), 1);
        assert_eq!(drop_slot(10.0, 56.0, 28.0, 5), 2);
        assert_eq!(drop_slot(900.0, 0.0, 28.0, 5), 5);
        assert_eq!(landing(1, 4), 3);
        assert_eq!(landing(3, 1), 1);
    }
}
