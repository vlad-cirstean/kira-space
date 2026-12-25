//! The op list as a tree, and which columns a width holds.

use std::collections::{HashMap, HashSet};

use kira_ui::scale::Space;
use kira_ui::scale::{
    OPS_COMMAND_MIN_W, OPS_KIND_W, OPS_SOURCE_W, OPS_SUBJECT_W, OPS_TIME_W, Width,
};
use kira_wire::oplog::Record;

const MAX_DEPTH: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TreeRow {
    /// Index in the listed records.
    pub at: usize,
    pub depth: usize,
    /// Has a parent op that is not listed, so the row keeps its "Via" note.
    pub via_parent: bool,
}

/// Newest-first `records` with children under their parent, oldest first. A cycle's newest member
/// becomes its root.
pub(super) fn order(records: &[&Record]) -> Vec<TreeRow> {
    let by_id: HashMap<&str, usize> = records
        .iter()
        .enumerate()
        .map(|(at, r)| (r.id.as_str(), at))
        .collect();
    let parent = |at: usize| {
        by_id
            .get(records[at].parent_id.as_str())
            .copied()
            .filter(|p| *p != at)
    };
    let mut roots = HashSet::new();
    for start in 0..records.len() {
        let mut seen = HashSet::new();
        let mut at = Some(start);
        while let Some(here) = at.filter(|here| seen.insert(*here)) {
            at = parent(here);
        }
        // Back on the start: it is on a cycle, whose lowest index is the newest member.
        if at == Some(start) && seen.iter().min() == Some(&start) {
            roots.insert(start);
        }
    }
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut top = Vec::new();
    for at in (0..records.len()).rev() {
        match parent(at).filter(|_| !roots.contains(&at)) {
            Some(p) => children.entry(p).or_default().push(at),
            None => top.push(at),
        }
    }
    for kids in children.values_mut() {
        kids.sort_by(|a, b| records[*a].started_at.cmp(&records[*b].started_at));
    }
    let mut out = Vec::with_capacity(records.len());
    let mut stack: Vec<(usize, usize)> = top.into_iter().map(|at| (at, 0)).collect();
    while let Some((at, depth)) = stack.pop() {
        out.push(TreeRow {
            at,
            depth,
            via_parent: depth == 0 && !records[at].parent_id.is_empty(),
        });
        let below = (depth + 1).min(MAX_DEPTH);
        stack.extend(
            children
                .get(&at)
                .into_iter()
                .flatten()
                .rev()
                .map(|k| (*k, below)),
        );
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Status,
    Time,
    Source,
    Subject,
    Kind,
    Duration,
    Rows,
    Command,
}

impl Column {
    const ALL: [Self; 8] = [
        Self::Status,
        Self::Time,
        Self::Source,
        Self::Subject,
        Self::Kind,
        Self::Duration,
        Self::Rows,
        Self::Command,
    ];

    /// The fixed width; the command column takes what is left.
    pub(super) fn width(self) -> f32 {
        match self {
            Self::Status => f32::from(Width::W11.px()),
            Self::Time => OPS_TIME_W,
            Self::Source => OPS_SOURCE_W,
            Self::Subject => OPS_SUBJECT_W,
            Self::Kind => OPS_KIND_W,
            Self::Duration => f32::from(Width::W16.px()),
            Self::Rows => f32::from(Width::W14.px()),
            Self::Command => 0.0,
        }
    }

    /// Higher drops first; `None` never drops.
    fn priority(self) -> Option<u8> {
        match self {
            Self::Status | Self::Command => None,
            Self::Subject => Some(1),
            Self::Rows => Some(2),
            Self::Time | Self::Duration => Some(3),
            Self::Kind => Some(4),
            Self::Source => Some(5),
        }
    }
}

/// The columns a panel `width` wide holds: the highest priority drops first, the rightmost of
/// equals before the others, until the command column keeps its minimum.
pub(super) fn fit(width: f32) -> Vec<Column> {
    let mut kept = Column::ALL.to_vec();
    if width <= 0.0 {
        return kept;
    }
    let needed = |kept: &[Column]| {
        let fixed: f32 = kept.iter().map(|c| c.width()).sum();
        let gap = f32::from(Space::S4.px());
        let gaps = gap * f32::from(u8::try_from(kept.len() - 1).unwrap_or(u8::MAX));
        fixed + OPS_COMMAND_MIN_W + gaps + 2.0 * gap
    };
    while needed(&kept) > width {
        // `max_by_key` keeps the last of equals: the rightmost.
        let drop = kept
            .iter()
            .enumerate()
            .filter_map(|(at, c)| Some((at, c.priority()?)))
            .max_by_key(|(_, priority)| *priority);
        let Some((at, _)) = drop else { break };
        kept.remove(at);
    }
    kept
}
