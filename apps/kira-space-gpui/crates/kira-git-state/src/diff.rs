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
}
