//! Roving-row key rules, apart from any element so the table is testable.

/// What the key rules read of a row.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NavRow {
    pub disabled: bool,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavAction {
    Move(usize),
    Expand(usize),
    Collapse(usize),
    None,
}

fn first_enabled(rows: &[NavRow], from: isize, step: isize) -> Option<usize> {
    let mut at = from;
    while at >= 0 && (at as usize) < rows.len() {
        if !rows[at as usize].disabled {
            return Some(at as usize);
        }
        at += step;
    }
    None
}

fn tree_right(rows: &[NavRow], active: usize) -> NavAction {
    let row = &rows[active];
    if row.has_children && !row.expanded {
        return NavAction::Expand(active);
    }
    match rows.get(active + 1) {
        Some(next) if row.expanded && !next.disabled && next.depth > row.depth => {
            NavAction::Move(active + 1)
        }
        _ => NavAction::None,
    }
}

fn tree_left(rows: &[NavRow], active: usize) -> NavAction {
    let row = &rows[active];
    if row.expanded && row.has_children {
        return NavAction::Collapse(active);
    }
    for i in (0..active).rev() {
        if rows[i].depth < row.depth {
            return if rows[i].disabled {
                NavAction::None
            } else {
                NavAction::Move(i)
            };
        }
    }
    NavAction::None
}

/// Up and Down skip disabled rows and never wrap; Left and Right walk a tree. `active` is `None`
/// while no row holds the stop. `key` is a GPUI key name (`up`, `down`, `home`, `end`, `left`,
/// `right`).
pub fn navigate(rows: &[NavRow], active: Option<usize>, key: &str, tree: bool) -> NavAction {
    let to = |index: Option<usize>| match index {
        Some(i) if Some(i) != active => NavAction::Move(i),
        _ => NavAction::None,
    };
    let at = active.map_or(-1, |a| a as isize);
    match key {
        "down" => to(first_enabled(rows, at + 1, 1)),
        "up" => match active {
            None => to(first_enabled(rows, 0, 1)),
            Some(_) => to(first_enabled(rows, at - 1, -1)),
        },
        "home" => to(first_enabled(rows, 0, 1)),
        "end" => to(first_enabled(rows, rows.len() as isize - 1, -1)),
        "right" | "left" if !tree => NavAction::None,
        "right" => active.map_or(NavAction::None, |a| tree_right(rows, a)),
        "left" => active.map_or(NavAction::None, |a| tree_left(rows, a)),
        _ => NavAction::None,
    }
}

/// Type-ahead: one repeated character cycles the rows that start with it, a longer buffer
/// prefix-matches from the active row. The owner calls `reset` after `TIMEOUT` without a key.
#[derive(Debug, Default)]
pub struct Typeahead {
    buffer: String,
}

impl Typeahead {
    pub const TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

    /// `rows` holds each row's text, `None` for a disabled row.
    pub fn press(
        &mut self,
        ch: char,
        rows: &[Option<&str>],
        active: Option<usize>,
    ) -> Option<usize> {
        self.buffer.extend(ch.to_lowercase());
        let first = self.buffer.chars().next()?;
        let cycling = self.buffer.chars().all(|c| c == first);
        let needle = if cycling {
            first.to_string()
        } else {
            self.buffer.clone()
        };
        let start = if cycling {
            active.map_or(0, |a| a + 1)
        } else {
            active.unwrap_or(0)
        };
        (0..rows.len())
            .map(|n| (start + n) % rows.len())
            .find(|&i| rows[i].is_some_and(|text| text.to_lowercase().starts_with(&needle)))
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(disabled: &[bool]) -> Vec<NavRow> {
        disabled
            .iter()
            .map(|&disabled| NavRow {
                disabled,
                ..NavRow::default()
            })
            .collect()
    }

    #[test]
    fn down_skips_disabled_and_stops_at_the_end() {
        let rows = flat(&[false, true, false]);
        assert_eq!(navigate(&rows, Some(0), "down", false), NavAction::Move(2));
        assert_eq!(navigate(&rows, Some(2), "down", false), NavAction::None);
        assert_eq!(navigate(&rows, Some(2), "up", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, None, "down", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, None, "up", false), NavAction::Move(0));
        assert_eq!(navigate(&rows, Some(0), "end", false), NavAction::Move(2));
    }

    #[test]
    fn tree_keys_expand_descend_and_climb() {
        let group = NavRow {
            has_children: true,
            ..NavRow::default()
        };
        let child = NavRow {
            depth: 1,
            ..NavRow::default()
        };
        let mut rows = vec![group.clone(), child.clone()];
        assert_eq!(
            navigate(&rows, Some(0), "right", true),
            NavAction::Expand(0)
        );
        rows[0].expanded = true;
        assert_eq!(navigate(&rows, Some(0), "right", true), NavAction::Move(1));
        assert_eq!(navigate(&rows, Some(1), "left", true), NavAction::Move(0));
        assert_eq!(
            navigate(&rows, Some(0), "left", true),
            NavAction::Collapse(0)
        );
        assert_eq!(navigate(&rows, Some(0), "right", false), NavAction::None);
    }

    #[test]
    fn typeahead_cycles_a_repeated_letter_and_prefix_matches_a_word() {
        let rows = [Some("alpha"), Some("beta"), Some("bravo"), None];
        let mut ahead = Typeahead::default();
        assert_eq!(ahead.press('b', &rows, Some(0)), Some(1));
        assert_eq!(ahead.press('b', &rows, Some(1)), Some(2));
        ahead.reset();
        assert_eq!(ahead.press('b', &rows, Some(2)), Some(1));
        assert_eq!(ahead.press('r', &rows, Some(1)), Some(2));
        ahead.reset();
        assert_eq!(ahead.press('x', &rows, Some(2)), None);
    }
}
