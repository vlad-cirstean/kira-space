//! Which commit each drawn row shows: the identity order, or branches grouped and collapsed.

use std::collections::HashSet;

use super::display_order::local_topo_order;
use crate::store::{CommitStore, UNRESOLVED_PARENT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TipRef {
    pub sha: String,
    pub key: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Commit,
    /// Stands for the rest of a collapsed branch.
    Collapsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowEntry {
    pub kind: RowKind,
    pub store_row: u32,
    pub group: u32,
    pub hidden_count: u32,
}

/// A branch shorter than this never collapses.
const MIN_COLLAPSIBLE: usize = 3;
pub const OTHER_GROUP_KEY: &str = "\u{0}other";

#[derive(Clone, Debug)]
struct Grouped {
    entries: Vec<RowEntry>,
    display_of: Vec<Option<u32>>,
    containing: Vec<u32>,
    keys: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RowPlan {
    /// `None` is the identity plan: display rows are store rows.
    grouped: Option<Grouped>,
    len: u32,
    store_len: u32,
    revision: u64,
}

impl RowPlan {
    pub fn identity(rows: u32, revision: u64) -> Self {
        Self {
            grouped: None,
            len: rows,
            store_len: rows,
            revision,
        }
    }

    /// Orders rows by the branch tips in `tips`, first tip first, collapsing each run of a
    /// branch but the first one.
    pub fn grouped(
        store: &CommitStore,
        tips: &[TipRef],
        expanded: &HashSet<String>,
        collapse: bool,
        revision: u64,
    ) -> Self {
        let rows = store.len() as usize;
        let rank = row_ranks(store, tips);
        let order = local_topo_order(
            rows,
            |row| store.parents(row as u32),
            |row| store.parent_sha(row as u32, 0),
        );
        let keys: Vec<String> = tips
            .iter()
            .map(|t| t.key.clone())
            .chain([OTHER_GROUP_KEY.to_owned()])
            .collect();

        let mut entries = Vec::new();
        let mut display_of = vec![None; rows];
        let mut containing = vec![0; rows];
        let mut push_commit =
            |entries: &mut Vec<RowEntry>, containing: &mut Vec<u32>, row: u32, group: u32| {
                let at = entries.len() as u32;
                entries.push(RowEntry {
                    kind: RowKind::Commit,
                    store_row: row,
                    group,
                    hidden_count: 0,
                });
                display_of[row as usize] = Some(at);
                containing[row as usize] = at;
            };
        let mut start = 0;
        while start < rows {
            let group = rank[order[start] as usize];
            let end = order[start..]
                .iter()
                .position(|&row| rank[row as usize] != group)
                .map_or(rows, |n| start + n);
            let run = &order[start..end];
            let fold = collapse
                && group != 0
                && run.len() > MIN_COLLAPSIBLE
                && !expanded.contains(&keys[group as usize]);
            if fold {
                push_commit(&mut entries, &mut containing, run[0], group);
                let at = entries.len() as u32;
                entries.push(RowEntry {
                    kind: RowKind::Collapsed,
                    store_row: run[1],
                    group,
                    hidden_count: run.len() as u32 - 1,
                });
                for &row in &run[1..] {
                    containing[row as usize] = at;
                }
            } else {
                for &row in run {
                    push_commit(&mut entries, &mut containing, row, group);
                }
            }
            start = end;
        }
        Self {
            len: entries.len() as u32,
            store_len: rows as u32,
            revision,
            grouped: Some(Grouped {
                entries,
                display_of,
                containing,
                keys,
            }),
        }
    }

    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn store_len(&self) -> u32 {
        self.store_len
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The entry of `display_row`, which is below [`RowPlan::len`].
    pub fn entry(&self, display_row: u32) -> RowEntry {
        match &self.grouped {
            Some(g) => g.entries[display_row as usize],
            None => RowEntry {
                kind: RowKind::Commit,
                store_row: display_row,
                group: 0,
                hidden_count: 0,
            },
        }
    }

    /// The display row showing `store_row` itself.
    pub fn display_row_of(&self, store_row: u32) -> Option<u32> {
        if store_row >= self.store_len {
            return None;
        }
        match &self.grouped {
            Some(g) => g.display_of[store_row as usize],
            None => Some(store_row),
        }
    }

    /// The display row showing `store_row`, or the placeholder that hides it.
    pub fn containing_display_row(&self, store_row: u32) -> u32 {
        match &self.grouped {
            Some(g) => g.containing[store_row as usize],
            None => store_row,
        }
    }

    pub fn group_key(&self, display_row: u32) -> &str {
        match &self.grouped {
            Some(g) => &g.keys[g.entries[display_row as usize].group as usize],
            None => "identity",
        }
    }
}

/// Each row's branch: the first tip that reaches it, else one past the last tip.
fn row_ranks(store: &CommitStore, tips: &[TipRef]) -> Vec<u32> {
    let rows = store.len();
    let other = tips.len() as u32;
    let mut tip_rank = std::collections::HashMap::new();
    for (i, tip) in tips.iter().enumerate() {
        tip_rank.entry(tip.sha.as_str()).or_insert(i as u32);
    }
    let mut ranks = vec![other; rows as usize];
    let mut pending_row: Vec<Option<u32>> = vec![None; rows as usize];
    let mut pending_sha = std::collections::HashMap::<String, u32>::new();
    for row in 0..rows {
        let sha = store.sha(row);
        let rank = [
            tip_rank.get(sha.as_str()).copied(),
            pending_row[row as usize],
            pending_sha.remove(&sha),
        ]
        .into_iter()
        .flatten()
        .fold(other, u32::min);
        ranks[row as usize] = rank;
        for (i, &parent) in store.parents(row).iter().enumerate() {
            if parent == UNRESOLVED_PARENT {
                if let Some(sha) = store.parent_sha(row, i) {
                    let slot = pending_sha.entry(sha).or_insert(rank);
                    *slot = (*slot).min(rank);
                }
            } else {
                let slot = &mut pending_row[parent as usize];
                *slot = Some(slot.map_or(rank, |r| r.min(rank)));
            }
        }
    }
    ranks
}

/// The parent columns of the drawn rows: hidden commits fold into their placeholder.
pub fn project_layout_input(
    plan: &RowPlan,
    store: &CommitStore,
    rows: u32,
) -> (Vec<u32>, Vec<i32>) {
    let len = plan.len() as usize;
    let mut unresolved = vec![0u32; len];
    // First-seen order, which the lane assignment depends on.
    let mut targets: Vec<Vec<u32>> = vec![Vec::new(); len];
    for store_row in 0..rows {
        let display = plan.containing_display_row(store_row);
        for &parent in store.parents(store_row) {
            if parent == UNRESOLVED_PARENT {
                unresolved[display as usize] += 1;
                continue;
            }
            let parent = plan.containing_display_row(parent as u32);
            if parent != display {
                let row = &mut targets[display as usize];
                if !row.contains(&parent) {
                    row.push(parent);
                }
            }
        }
    }
    let mut offsets = Vec::with_capacity(len + 1);
    let mut parents = Vec::new();
    for d in 0..len {
        offsets.push(parents.len() as u32);
        parents.extend(std::iter::repeat_n(
            UNRESOLVED_PARENT,
            unresolved[d] as usize,
        ));
        parents.extend(targets[d].iter().map(|&t| t as i32));
    }
    offsets.push(parents.len() as u32);
    (offsets, parents)
}

#[cfg(test)]
#[path = "row_plan_tests.rs"]
mod tests;
