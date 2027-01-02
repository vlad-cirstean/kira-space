//! Moves line ranges from one version of a file to another through the hunks between them.

use kira_wire::gitreview::LineRange;
use kira_wire::porcelain::{DiffHunk, DiffLineKind};

use crate::ranges::{intersect, normalize, range};

/// The lines of `ranges` that survive in the new version, which has `new_count` lines.
pub fn project_ranges(ranges: &[LineRange], hunks: &[DiffHunk], new_count: i64) -> Vec<LineRange> {
    let ranges = normalize(ranges);
    if hunks.is_empty() {
        return clamp(&ranges, new_count);
    }
    let mut out = Vec::new();
    for one in &ranges {
        project_one(one, hunks, &mut out);
    }
    clamp(&normalize(&out), new_count)
}

/// Lines between hunks shift by an offset; inside a hunk only context lines have a new number.
fn project_one(one: &LineRange, hunks: &[DiffHunk], out: &mut Vec<LineRange>) {
    let mut offset = 0;
    let mut covered = 0;
    for hunk in hunks {
        let end = hunk.old_start + hunk.old_lines - 1;
        if let Some((from, to)) = overlap(one, covered + 1, hunk.old_start - 1) {
            out.push(range(from + offset, to + offset));
        }
        if let Some((from, to)) = overlap(one, hunk.old_start, end) {
            let kept = hunk.lines.iter().filter_map(|line| {
                let old = line.old_line?;
                let inside = line.kind == DiffLineKind::CONTEXT && (from..=to).contains(&old);
                inside.then_some(line.new_line?)
            });
            out.extend(kept.map(|new| range(new, new)));
        }
        offset += hunk.new_lines - hunk.old_lines;
        covered = covered.max(end);
    }
    if let Some((from, to)) = overlap(one, covered + 1, i64::MAX) {
        out.push(range(
            from.saturating_add(offset),
            to.saturating_add(offset),
        ));
    }
}

fn overlap(one: &LineRange, low: i64, high: i64) -> Option<(i64, i64)> {
    let from = one.start.max(low);
    let to = one.end.min(high);
    (from <= to).then_some((from, to))
}

fn clamp(ranges: &[LineRange], new_count: i64) -> Vec<LineRange> {
    if new_count <= 0 {
        return Vec::new();
    }
    let kept = ranges.iter().filter(|r| r.start <= new_count);
    let cut = kept.map(|r| range(r.start, r.end.min(new_count)));
    normalize(&cut.collect::<Vec<_>>())
}

/// The lines of `ranges`, in old numbers, that the patch deletes or rewrites.
pub fn deleted_ranges(ranges: &[LineRange], hunks: &[DiffHunk]) -> Vec<LineRange> {
    let lines = hunks.iter().flat_map(|hunk| &hunk.lines);
    let deleted = lines
        .filter(|line| line.kind == DiffLineKind::DEL)
        .filter_map(|line| line.old_line.map(|old| range(old, old)));
    intersect(ranges, &deleted.collect::<Vec<_>>())
}
