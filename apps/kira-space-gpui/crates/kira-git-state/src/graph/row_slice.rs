//! What one display row of the graph column draws.

use crate::store::{CommitStore, DecorationRef};

use super::{Edge, LayoutStore, RowKind, RowPlan};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeKind {
    #[default]
    Commit,
    Merge,
    Stash,
    Collapsed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSlice {
    /// `None` while the layout has not reached the row: no node is drawn.
    pub lane: Option<u32>,
    pub color: u32,
    pub lane_count: u32,
    pub node_kind: NodeKind,
    pub segments: Vec<Edge>,
    pub is_head: bool,
}

/// The slice of display row `row`. `current` is false while the layout belongs to other rows.
pub fn row_slice(
    layout: &LayoutStore,
    store: &CommitStore,
    plan: &RowPlan,
    row: u32,
    current: bool,
) -> RowSlice {
    let mut slice = RowSlice {
        lane_count: layout.lane_count(),
        ..RowSlice::default()
    };
    if !current || row >= layout.row_count() {
        return slice;
    }
    let entry = plan.entry(row);
    layout.segments_in_row(row, &mut slice.segments);
    slice.lane = Some(layout.lane_of(row));
    slice.color = layout.color_of(row);
    if entry.kind == RowKind::Collapsed {
        slice.node_kind = NodeKind::Collapsed;
        return slice;
    }
    let decorations = store.decorations(entry.store_row);
    // A stash has two parents, but its badge and subject say stash.
    slice.node_kind = if decorations
        .iter()
        .any(|r| matches!(r, DecorationRef::Stash { .. }))
    {
        NodeKind::Stash
    } else if store.parents(entry.store_row).len() > 1 {
        NodeKind::Merge
    } else {
        NodeKind::Commit
    };
    slice.is_head = decorations.iter().any(|r| {
        matches!(
            r,
            DecorationRef::Head | DecorationRef::Branch { is_head: true, .. }
        )
    });
    slice
}
