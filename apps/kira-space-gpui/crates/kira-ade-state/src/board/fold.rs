//! Which branch rows of a card show while it is folded.

use std::collections::HashSet;

use kira_wire::adewire::Branch;

pub const FOLD_CAP: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoldRow {
    pub id: String,
    pub depth: usize,
    pub temp: bool,
    pub keep: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fold {
    pub shown: HashSet<String>,
    pub hidden: usize,
}

/// The row and its ancestors: each the nearest earlier row with a smaller depth.
fn chain(rows: &[FoldRow], i: usize) -> Vec<&str> {
    let mut out = vec![rows[i].id.as_str()];
    let mut depth = rows[i].depth;
    for row in rows[..i].iter().rev() {
        if depth == 0 {
            break;
        }
        if row.depth < depth {
            out.push(&row.id);
            depth = row.depth;
        }
    }
    out
}

/// Rows in the order the card lists them.
pub fn fold_rows(rows: &[FoldRow], cap: usize) -> Fold {
    let mut shown: HashSet<String> = HashSet::new();
    for (i, row) in rows.iter().enumerate() {
        if row.keep {
            shown.extend(chain(rows, i).into_iter().map(str::to_string));
        }
    }
    for (i, row) in rows.iter().enumerate() {
        if row.temp || shown.contains(&row.id) {
            continue;
        }
        let need: Vec<&str> = chain(rows, i)
            .into_iter()
            .filter(|id| !shown.contains(*id))
            .collect();
        if shown.len() + need.len() <= cap {
            shown.extend(need.into_iter().map(str::to_string));
        }
    }
    if shown.is_empty()
        && let Some(first) = rows.first()
    {
        shown.insert(first.id.clone());
    }
    let hidden = rows.len().saturating_sub(shown.len());
    Fold { shown, hidden }
}

/// A row that always shows: it needs the owner or is live work.
pub fn keep_shown(branch: &Branch, has_pr: bool, session_live: bool) -> bool {
    has_pr
        || !branch.dirty.is_empty()
        || session_live
        || branch
            .setup
            .as_ref()
            .is_some_and(|s| s.state == "running" || s.state == "failed")
        || !branch.worktree_op.is_empty()
        || !branch.worktree_error.is_empty()
        || branch.rebase_in_progress
}

#[cfg(test)]
mod tests {
    use kira_wire::adewire::WorktreeSetup;

    use super::*;

    fn row(id: &str, depth: usize) -> FoldRow {
        FoldRow {
            id: id.into(),
            depth,
            ..FoldRow::default()
        }
    }

    fn temp(id: &str, depth: usize) -> FoldRow {
        FoldRow {
            temp: true,
            ..row(id, depth)
        }
    }

    fn keep(mut row: FoldRow) -> FoldRow {
        row.keep = true;
        row
    }

    fn shown(rows: &[FoldRow], cap: usize) -> Vec<String> {
        let mut ids: Vec<String> = fold_rows(rows, cap).shown.into_iter().collect();
        ids.sort();
        ids
    }

    #[test]
    fn temp_rows_never_fill_free_slots() {
        let rows = [row("a", 0), temp("b", 0), row("c", 0)];
        assert_eq!(shown(&rows, FOLD_CAP), ["a", "c"]);
        assert_eq!(fold_rows(&rows, FOLD_CAP).hidden, 1);
    }

    #[test]
    fn a_keep_row_shows_past_the_cap_with_its_ancestors() {
        let mut rows = vec![row("a", 0), row("b", 1), row("c", 2)];
        rows.extend(["d", "e", "f", "g"].map(|id| row(id, 0)));
        rows.push(keep(temp("k", 0)));
        assert_eq!(shown(&rows, 1), ["k"]);
        let nested = [row("p", 0), temp("q", 1), keep(row("r", 2)), row("s", 0)];
        assert_eq!(shown(&nested, 2), ["p", "q", "r"]);
    }

    #[test]
    fn ancestors_count_against_the_cap() {
        let child = [temp("p", 0), row("c", 1)];
        assert_eq!(shown(&child, FOLD_CAP), ["c", "p"]);
        let deep = [row("a", 0), row("b", 1), row("c", 2), row("d", 0)];
        assert_eq!(shown(&deep, 2), ["a", "b"]);
    }

    #[test]
    fn all_temp_shows_the_first_row() {
        let rows = [temp("a", 0), temp("b", 0)];
        assert_eq!(shown(&rows, FOLD_CAP), ["a"]);
        assert_eq!(fold_rows(&[], FOLD_CAP).hidden, 0);
    }

    #[test]
    fn each_live_signal_keeps_a_quiet_row() {
        let quiet = Branch::default();
        assert!(!keep_shown(&quiet, false, false));
        assert!(keep_shown(&quiet, true, false));
        assert!(keep_shown(&quiet, false, true));
        for live in [
            Branch {
                rebase_in_progress: true,
                ..Branch::default()
            },
            Branch {
                worktree_op: "creating".into(),
                ..Branch::default()
            },
            Branch {
                worktree_error: "boom".into(),
                ..Branch::default()
            },
            Branch {
                setup: Some(WorktreeSetup {
                    state: "failed".into(),
                    ..WorktreeSetup::default()
                }),
                ..Branch::default()
            },
        ] {
            assert!(keep_shown(&live, false, false));
        }
    }
}
