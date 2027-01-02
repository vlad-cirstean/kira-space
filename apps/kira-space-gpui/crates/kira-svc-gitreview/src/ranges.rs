//! Sets of 1-based, inclusive line ranges.

use kira_wire::gitreview::LineRange;

pub fn range(start: i64, end: i64) -> LineRange {
    LineRange { start, end }
}

/// Sorted, with overlapping and touching ranges merged and reversed ones dropped.
pub fn normalize(ranges: &[LineRange]) -> Vec<LineRange> {
    let mut clean: Vec<LineRange> = ranges
        .iter()
        .filter(|r| r.end >= r.start)
        .cloned()
        .collect();
    clean.sort_by_key(|r| r.start);
    let mut out: Vec<LineRange> = Vec::with_capacity(clean.len());
    for next in clean {
        match out.last_mut() {
            Some(last) if next.start <= last.end.saturating_add(1) => {
                last.end = last.end.max(next.end);
            }
            _ => out.push(next),
        }
    }
    out
}

pub fn union(a: &[LineRange], b: &[LineRange]) -> Vec<LineRange> {
    normalize(&[a, b].concat())
}

/// The lines of `a` that are not in `b`.
pub fn subtract(a: &[LineRange], b: &[LineRange]) -> Vec<LineRange> {
    let b = normalize(b);
    let mut out = Vec::new();
    for mut rest in normalize(a) {
        for cut in &b {
            if rest.start > rest.end {
                break;
            }
            if cut.end < rest.start || cut.start > rest.end {
                continue;
            }
            if cut.start > rest.start {
                out.push(range(rest.start, cut.start - 1));
            }
            rest.start = if cut.end < rest.end {
                cut.end + 1
            } else {
                rest.end + 1
            };
        }
        if rest.start <= rest.end {
            out.push(rest);
        }
    }
    normalize(&out)
}

pub fn intersect(a: &[LineRange], b: &[LineRange]) -> Vec<LineRange> {
    subtract(a, &subtract(a, b))
}

/// Every line of a file, as ranges.
pub fn expand(line_count: i64) -> Vec<LineRange> {
    if line_count <= 0 {
        return Vec::new();
    }
    vec![range(1, line_count)]
}

pub fn count_lines(ranges: &[LineRange]) -> i64 {
    normalize(ranges).iter().map(|r| r.end - r.start + 1).sum()
}
