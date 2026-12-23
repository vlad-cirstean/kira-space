//! Line ranges of a review: 1-based and inclusive.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

/// Valid ranges, sorted, with overlapping and adjacent ones merged.
pub fn normalize_ranges(ranges: &[LineRange]) -> Vec<LineRange> {
    let mut sorted: Vec<LineRange> = ranges
        .iter()
        .copied()
        .filter(|r| r.start >= 1 && r.end >= r.start)
        .collect();
    sorted.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<LineRange> = Vec::new();
    for range in sorted {
        match merged.last_mut() {
            Some(last) if range.start <= last.end.saturating_add(1) => {
                last.end = last.end.max(range.end);
            }
            _ => merged.push(range),
        }
    }
    merged
}

pub fn clamp_ranges(ranges: &[LineRange], line_count: u32) -> Vec<LineRange> {
    normalize_ranges(ranges)
        .into_iter()
        .map(|r| LineRange {
            start: r.start,
            end: r.end.min(line_count),
        })
        .filter(|r| r.start <= r.end)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    None,
    Partial,
    Full,
}

/// `ranges` must be normalized: an overlap would count twice.
pub fn coverage(target: LineRange, ranges: &[LineRange]) -> Coverage {
    if target.end < target.start {
        return Coverage::None;
    }
    let covered: u32 = ranges
        .iter()
        .filter_map(|r| {
            let (start, end) = (r.start.max(target.start), r.end.min(target.end));
            (start <= end).then(|| end - start + 1)
        })
        .sum();
    match covered {
        0 => Coverage::None,
        n if n > target.end - target.start => Coverage::Full,
        _ => Coverage::Partial,
    }
}

/// Lines of a selection given as 0-based (line, column) ends. A drag ending at column 0 leaves that
/// line out.
pub fn selection_to_range(start: (u32, u32), end: (u32, u32)) -> LineRange {
    let last = if end.1 == 0 && end.0 > start.0 {
        end.0 - 1
    } else {
        end.0
    };
    LineRange {
        start: start.0 + 1,
        end: last.max(start.0) + 1,
    }
}

/// The new-side span of a hunk's changed lines, from the `(is_context, new_line)` of each.
pub fn hunk_change_block(
    lines: impl IntoIterator<Item = (bool, Option<u32>)>,
) -> Option<LineRange> {
    let mut block: Option<LineRange> = None;
    for (context, line) in lines {
        let Some(line) = line.filter(|_| !context) else {
            continue;
        };
        block
            .get_or_insert(LineRange {
                start: line,
                end: line,
            })
            .end = line;
    }
    block
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: u32, end: u32) -> LineRange {
        LineRange { start, end }
    }

    #[test]
    fn ranges_merge_clamp_and_cover() {
        assert_eq!(normalize_ranges(&[r(0, 3), r(5, 4), r(2, 4)]), [r(2, 4)]);
        assert_eq!(
            normalize_ranges(&[r(10, 20), r(1, 5), r(15, 25)]),
            [r(1, 5), r(10, 25)]
        );
        assert_eq!(normalize_ranges(&[r(1, 5), r(6, 10)]), [r(1, 10)]);
        assert_eq!(normalize_ranges(&[r(1, 5), r(7, 10)]), [r(1, 5), r(7, 10)]);
        assert_eq!(normalize_ranges(&[r(1, 20), r(5, 10)]), [r(1, 20)]);
        assert_eq!(clamp_ranges(&[r(5, 200)], 50), [r(5, 50)]);
        assert_eq!(clamp_ranges(&[r(60, 80)], 50), []);
        assert_eq!(coverage(r(10, 20), &[r(1, 5)]), Coverage::None);
        assert_eq!(coverage(r(10, 20), &[r(10, 20)]), Coverage::Full);
        assert_eq!(coverage(r(10, 20), &[r(15, 25)]), Coverage::Partial);
        assert_eq!(
            coverage(r(10, 20), &[r(18, 25), r(5, 12)]),
            Coverage::Partial
        );
        let twice = [r(1, 60), r(1, 60)];
        assert_eq!(
            coverage(r(1, 100), &normalize_ranges(&twice)),
            Coverage::Partial
        );
    }

    #[test]
    fn selections_and_hunks_give_their_lines() {
        assert_eq!(selection_to_range((4, 2), (4, 9)), r(5, 5));
        assert_eq!(selection_to_range((2, 0), (5, 0)), r(3, 5));
        assert_eq!(selection_to_range((2, 0), (5, 4)), r(3, 6));
        assert_eq!(selection_to_range((2, 0), (2, 0)), r(3, 3));
        let mixed = [
            (true, Some(8)),
            (false, None),
            (false, Some(9)),
            (false, Some(10)),
            (true, Some(11)),
        ];
        assert_eq!(hunk_change_block(mixed), Some(r(9, 10)));
        assert_eq!(hunk_change_block([(false, None), (false, None)]), None);
    }
}
