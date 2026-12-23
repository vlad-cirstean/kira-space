//! The row index against a scan of every edge, with far parents arriving on later pages.

use super::*;
use crate::graph::{Frontier, LayoutInput, layout_append};
use crate::store::{CommitRecord, CommitStore};

/// A chain where every 7th row also reaches a parent far below, past several blocks.
fn records(n: u32) -> Vec<CommitRecord> {
    let sha = |row: u32| format!("{row:040x}");
    (0..n)
        .map(|row| {
            let mut parents = Vec::new();
            if row + 1 < n {
                parents.push(sha(row + 1));
            }
            if row % 7 == 0 {
                let far = row + 3 + (row * 31) % 300;
                if far < n {
                    parents.push(sha(far));
                }
            }
            CommitRecord {
                sha: sha(row),
                parents,
                ..CommitRecord::default()
            }
        })
        .collect()
}

#[test]
fn every_row_gets_exactly_the_edges_that_cross_it() {
    let records = records(600);
    let mut store = CommitStore::default();
    let mut frontier = Frontier::default();
    let mut layout = LayoutStore::default();
    for page in records.chunks(90) {
        let from = store.len();
        store.append_records(page);
        let resolved = store.take_resolved();
        let input = LayoutInput::of(&store, from, store.len(), &resolved);
        let chunk = layout_append(input, &mut frontier);
        layout.append(&chunk).expect("in order");
        assert_eq!(layout.append(&chunk), Err(OutOfOrderChunk));

        let mut found = Vec::new();
        for row in 0..layout.row_count() {
            layout.segments_in_row(row, &mut found);
            let scanned: Vec<Edge> = layout
                .edges
                .iter()
                .copied()
                .filter(|e| e.from_row <= row && (e.to_row == UNRESOLVED_ROW || row <= e.to_row))
                .collect();
            let mut found = found.clone();
            found.sort_by_key(|e| (e.from_row, e.to_row, e.from_lane, e.run_lane));
            let mut scanned = scanned;
            scanned.sort_by_key(|e| (e.from_row, e.to_row, e.from_lane, e.run_lane));
            assert_eq!(found, scanned, "row {row}");
        }
    }
}
