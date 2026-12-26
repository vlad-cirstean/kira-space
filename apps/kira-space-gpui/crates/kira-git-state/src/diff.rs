//! Carrying a line number across the two sides of a diff.

use kira_wire::porcelain::{DiffHunk, DiffLine};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffSide {
    Old,
    New,
}

impl DiffSide {
    fn other(self) -> Self {
        match self {
            Self::Old => Self::New,
            Self::New => Self::Old,
        }
    }

    fn line(self, line: &DiffLine) -> Option<i64> {
        match self {
            Self::Old => line.old_line,
            Self::New => line.new_line,
        }
    }

    fn start(self, hunk: &DiffHunk) -> i64 {
        match self {
            Self::Old => hunk.old_start,
            Self::New => hunk.new_start,
        }
    }
}

/// The line on `side` of one diff line; a line that side lacks takes the one after the previous.
fn line_on(hunk: &DiffHunk, index: usize, side: DiffSide) -> i64 {
    let number = hunk.lines.get(index).and_then(|line| side.line(line));
    number
        .or_else(|| {
            hunk.lines[..index]
                .iter()
                .rev()
                .find_map(|line| side.line(line))
                .map(|n| n + 1)
        })
        .unwrap_or_else(|| side.start(hunk))
        .max(1)
}

/// Where `line` of the `from` side sits on the other side.
pub fn map_line_across_diff(hunks: &[DiffHunk], line: i64, from: DiffSide) -> i64 {
    if hunks.is_empty() {
        return line;
    }
    for hunk in hunks {
        if let Some(index) = hunk.lines.iter().position(|l| from.line(l) == Some(line)) {
            return line_on(hunk, index, from.other());
        }
    }
    let mut delta = 0;
    for hunk in hunks {
        let old_end = hunk.old_start + hunk.old_lines;
        let new_end = hunk.new_start + hunk.new_lines;
        let (end, shift) = match from {
            DiffSide::Old => (old_end, new_end - old_end),
            DiffSide::New => (new_end, old_end - new_end),
        };
        if end > line {
            break;
        }
        delta = shift;
    }
    (line + delta).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_map_inside_and_outside_the_hunks() {
        let line = |old_line, new_line| DiffLine {
            old_line,
            new_line,
            ..DiffLine::default()
        };
        let hunks = [DiffHunk {
            old_start: 10,
            old_lines: 3,
            new_start: 10,
            new_lines: 5,
            lines: vec![
                line(Some(10), Some(10)),
                line(Some(11), None),
                line(Some(12), None),
                line(None, Some(11)),
                line(None, Some(12)),
                line(None, Some(13)),
                line(None, Some(14)),
            ],
            ..DiffHunk::default()
        }];
        let map = |n, side| map_line_across_diff(&hunks, n, side);
        assert_eq!(map(10, DiffSide::Old), 10);
        assert_eq!(map(12, DiffSide::Old), 11);
        assert_eq!(map(12, DiffSide::New), 13);
        assert_eq!(map(3, DiffSide::Old), 3);
        assert_eq!(map(20, DiffSide::Old), 22);
        assert_eq!(map(22, DiffSide::New), 20);
        assert_eq!(map_line_across_diff(&[], 7, DiffSide::Old), 7);
    }

    fn hunk(old: (i64, i64), new: (i64, i64), lines: &[(Option<i64>, Option<i64>)]) -> DiffHunk {
        DiffHunk {
            old_start: old.0,
            old_lines: old.1,
            new_start: new.0,
            new_lines: new.1,
            lines: lines
                .iter()
                .map(|&(old_line, new_line)| DiffLine {
                    old_line,
                    new_line,
                    ..DiffLine::default()
                })
                .collect(),
            ..DiffHunk::default()
        }
    }

    #[test]
    fn a_line_between_hunks_takes_the_shift_of_the_one_before_it() {
        let first = hunk((10, 3), (10, 5), &[(Some(10), Some(10))]);
        let second = hunk((30, 5), (32, 4), &[(Some(33), Some(32))]);
        let hunks = [first, second];
        assert_eq!(map_line_across_diff(&hunks, 20, DiffSide::Old), 22);
        assert_eq!(map_line_across_diff(&hunks, 100, DiffSide::Old), 101);
    }

    #[test]
    fn an_added_or_deleted_file_clamps_the_missing_side_to_the_first_line() {
        let added = [hunk((0, 0), (1, 2), &[(None, Some(1)), (None, Some(2))])];
        assert_eq!(map_line_across_diff(&added, 1, DiffSide::New), 1);
        assert_eq!(map_line_across_diff(&added, 2, DiffSide::New), 1);
        let deleted = [hunk((1, 2), (0, 0), &[(Some(1), None), (Some(2), None)])];
        assert_eq!(map_line_across_diff(&deleted, 1, DiffSide::Old), 1);
        assert_eq!(map_line_across_diff(&deleted, 2, DiffSide::Old), 1);
    }
}
