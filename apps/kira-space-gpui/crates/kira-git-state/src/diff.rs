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

    #[test]
    fn shifts_follow_the_hunk_before_and_stay_on_the_file() {
        let added = |n| DiffLine {
            new_line: Some(n),
            ..DiffLine::default()
        };
        let removed = |n| DiffLine {
            old_line: Some(n),
            ..DiffLine::default()
        };
        let hunk = |(old_start, old_lines), (new_start, new_lines), lines| DiffHunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
            lines,
            ..DiffHunk::default()
        };

        // Net +2, then net -1: between them the first counts, past the last both do.
        let two = [
            hunk((10, 3), (10, 5), vec![]),
            hunk((30, 5), (32, 4), vec![]),
        ];
        assert_eq!(map_line_across_diff(&two, 5, DiffSide::Old), 5);
        assert_eq!(map_line_across_diff(&two, 20, DiffSide::Old), 22);
        assert_eq!(map_line_across_diff(&two, 100, DiffSide::Old), 101);

        let insertion = [hunk((5, 0), (5, 3), vec![added(5), added(6), added(7)])];
        assert_eq!(map_line_across_diff(&insertion, 10, DiffSide::Old), 13);
        assert_eq!(map_line_across_diff(&insertion, 10, DiffSide::New), 7);
        assert_eq!(map_line_across_diff(&insertion, 1000, DiffSide::Old), 1003);
        let deletion = [hunk(
            (5, 3),
            (5, 0),
            vec![removed(5), removed(6), removed(7)],
        )];
        assert_eq!(map_line_across_diff(&deletion, 10, DiffSide::Old), 7);
        assert_eq!(map_line_across_diff(&deletion, 10, DiffSide::New), 13);

        // The absent side of an added or deleted file starts at 0; lines stay 1-based.
        let new_file = [hunk((0, 0), (1, 2), vec![added(1), added(2)])];
        assert_eq!(map_line_across_diff(&new_file, 1, DiffSide::New), 1);
        let gone = [hunk((1, 2), (0, 0), vec![removed(1), removed(2)])];
        assert_eq!(map_line_across_diff(&gone, 2, DiffSide::Old), 1);
    }
}
