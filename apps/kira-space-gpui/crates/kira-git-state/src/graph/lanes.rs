//! Lane assignment over one page, continuing from the frontier the last page left.

use std::collections::HashMap;

use crate::store::CommitStore;

pub const PALETTE_SIZE: u32 = 8;

/// The far end of an edge whose parent is not loaded.
pub const UNRESOLVED_ROW: u32 = u32::MAX;

/// Rows `from..to` and the parent columns of every row up to `to`.
#[derive(Clone, Copy, Debug)]
pub struct LayoutInput<'a> {
    pub from: u32,
    pub to: u32,
    pub parent_offsets: &'a [u32],
    pub parent_rows: &'a [i32],
    /// Slots that became loaded since the last page.
    pub resolved_slots: &'a [u32],
}

impl<'a> LayoutInput<'a> {
    /// Rows `from..to` of the store, with the slots it resolved.
    pub fn of(store: &'a CommitStore, from: u32, to: u32, resolved_slots: &'a [u32]) -> Self {
        Self {
            from,
            to,
            parent_offsets: store.parent_offsets(),
            parent_rows: store.parent_rows(),
            resolved_slots,
        }
    }
}

/// A line from a child row down to a parent row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from_row: u32,
    pub to_row: u32,
    pub from_lane: u32,
    pub to_lane: u32,
    pub color: u32,
    /// The lane the line runs down between its ends.
    pub run_lane: u32,
}

/// A change to an edge an earlier chunk emitted, by its global index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgePatch {
    pub edge: u32,
    pub to_row: Option<u32>,
    pub to_lane: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutChunk {
    pub from: u32,
    pub to: u32,
    pub lane_of: Vec<u32>,
    pub color_of: Vec<u32>,
    /// Edges leaving rows of this chunk, by `from_row`.
    pub edges: Vec<Edge>,
    /// `edges[edge_index[i]..edge_index[i + 1]]` leave row `from + i`.
    pub edge_index: Vec<u32>,
    pub patches: Vec<EdgePatch>,
    pub lane_count: u32,
    pub max_edge_span: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Empty,
    /// Waiting for a parent that is not loaded.
    Pending,
    Row(u32),
}

#[derive(Clone, Copy, Debug)]
struct PendingEdge {
    lane: u32,
    edge: u32,
}

/// What the next page continues from.
#[derive(Clone, Debug, Default)]
pub struct Frontier {
    pub next_row: u32,
    open: Vec<Lane>,
    lane_colors: Vec<u32>,
    lane_edge: Vec<Option<u32>>,
    next_color: u32,
    next_edge: u32,
    pending: HashMap<u32, PendingEdge>,
}

impl Frontier {
    pub fn lane_count(&self) -> u32 {
        self.open.len() as u32
    }

    fn find_expecting(&self, row: u32) -> Option<u32> {
        self.open
            .iter()
            .position(|lane| *lane == Lane::Row(row))
            .map(|i| i as u32)
    }

    fn allocate_lane(&mut self) -> u32 {
        if let Some(lane) = self.open.iter().position(|l| *l == Lane::Empty) {
            return lane as u32;
        }
        self.open.push(Lane::Empty);
        self.lane_colors.push(0);
        self.lane_edge.push(None);
        self.open.len() as u32 - 1
    }

    /// The next colour in turn that no neighbouring open lane has.
    fn assign_color(&mut self, lane: u32) -> u32 {
        let lane = lane as usize;
        let mut used = [None; 2];
        if lane > 0 && self.open[lane - 1] != Lane::Empty {
            used[0] = Some(self.lane_colors[lane - 1]);
        }
        if lane + 1 < self.open.len() && self.open[lane + 1] != Lane::Empty {
            used[1] = Some(self.lane_colors[lane + 1]);
        }
        let mut color = self.next_color % PALETTE_SIZE;
        for _ in 0..PALETTE_SIZE {
            if !used.contains(&Some(color)) {
                break;
            }
            color = (color + 1) % PALETTE_SIZE;
        }
        self.next_color = (color + 1) % PALETTE_SIZE;
        self.lane_colors[lane] = color;
        color
    }
}

struct EdgeBuffer {
    start: u32,
    edges: Vec<Edge>,
    patches: Vec<EdgePatch>,
    max_span: u32,
}

impl EdgeBuffer {
    fn append(
        &mut self,
        from_row: u32,
        to_row: u32,
        from_lane: u32,
        to_lane: u32,
        color: u32,
    ) -> u32 {
        self.edges.push(Edge {
            from_row,
            to_row,
            from_lane,
            to_lane,
            color,
            run_lane: to_lane,
        });
        if to_row != UNRESOLVED_ROW {
            self.max_span = self.max_span.max(to_row - from_row);
        }
        self.start + self.edges.len() as u32 - 1
    }

    fn local(&mut self, edge: u32) -> Option<&mut Edge> {
        let index = edge.checked_sub(self.start)?;
        self.edges.get_mut(index as usize)
    }

    fn patch_target(&mut self, edge: u32, to_row: u32) {
        if let Some(local) = self.local(edge) {
            local.to_row = to_row;
            let span = to_row.saturating_sub(local.from_row);
            self.max_span = self.max_span.max(span);
        } else {
            self.patches.push(EdgePatch {
                edge,
                to_row: Some(to_row),
                to_lane: None,
            });
        }
    }

    fn patch_convergence(&mut self, edge: u32, to_lane: u32) {
        if let Some(local) = self.local(edge) {
            local.to_lane = to_lane;
        } else {
            self.patches.push(EdgePatch {
                edge,
                to_row: None,
                to_lane: Some(to_lane),
            });
        }
    }
}

/// Lays out `input`'s rows after `frontier` and advances it.
pub fn layout_append(input: LayoutInput<'_>, frontier: &mut Frontier) -> LayoutChunk {
    let state = frontier;
    let mut edges = EdgeBuffer {
        start: state.next_edge,
        edges: Vec::new(),
        patches: Vec::new(),
        max_span: 0,
    };
    for slot in input.resolved_slots {
        let Some(pending) = state.pending.remove(slot) else {
            continue;
        };
        let row = input.parent_rows[*slot as usize] as u32;
        edges.patch_target(pending.edge, row);
        state.open[pending.lane as usize] = Lane::Row(row);
        state.lane_edge[pending.lane as usize] = Some(pending.edge);
    }

    let count = (input.to - input.from) as usize;
    let mut lane_of = Vec::with_capacity(count);
    let mut color_of = Vec::with_capacity(count);
    for row in input.from..input.to {
        let claimed = match state.find_expecting(row) {
            Some(lane) => lane,
            None => {
                let lane = state.allocate_lane();
                state.assign_color(lane);
                lane
            }
        };
        let claimed_at = claimed as usize;
        lane_of.push(claimed);
        color_of.push(state.lane_colors[claimed_at]);

        for lane in 0..state.open.len() {
            if lane == claimed_at || state.open[lane] != Lane::Row(row) {
                continue;
            }
            if let Some(edge) = state.lane_edge[lane] {
                edges.patch_convergence(edge, claimed);
            }
            state.open[lane] = Lane::Empty;
            state.lane_edge[lane] = None;
        }

        let start = input.parent_offsets[row as usize] as usize;
        let end = input.parent_offsets[row as usize + 1] as usize;
        if start == end {
            state.open[claimed_at] = Lane::Empty;
            state.lane_edge[claimed_at] = None;
            continue;
        }
        let color = state.lane_colors[claimed_at];
        let first = input.parent_rows[start];
        if first < 0 {
            state.open[claimed_at] = Lane::Pending;
            let edge = edges.append(row, UNRESOLVED_ROW, claimed, claimed, color);
            state.pending.insert(
                start as u32,
                PendingEdge {
                    lane: claimed,
                    edge,
                },
            );
        } else {
            state.open[claimed_at] = Lane::Row(first as u32);
            state.lane_edge[claimed_at] =
                Some(edges.append(row, first as u32, claimed, claimed, color));
        }

        for (slot, &parent) in input
            .parent_rows
            .iter()
            .enumerate()
            .take(end)
            .skip(start + 1)
        {
            let lane = state.allocate_lane();
            let color = state.assign_color(lane);
            if parent < 0 {
                state.open[lane as usize] = Lane::Pending;
                let edge = edges.append(row, UNRESOLVED_ROW, claimed, lane, color);
                state
                    .pending
                    .insert(slot as u32, PendingEdge { lane, edge });
            } else {
                state.open[lane as usize] = Lane::Row(parent as u32);
                state.lane_edge[lane as usize] =
                    Some(edges.append(row, parent as u32, claimed, lane, color));
            }
        }
    }

    state.next_row = input.to;
    state.next_edge = edges.start + edges.edges.len() as u32;
    let mut edge_index = vec![0; count + 1];
    let mut cursor = 0;
    for row in input.from..input.to {
        while edges.edges.get(cursor).is_some_and(|e| e.from_row == row) {
            cursor += 1;
        }
        edge_index[(row - input.from) as usize + 1] = cursor as u32;
    }
    LayoutChunk {
        from: input.from,
        to: input.to,
        lane_of,
        color_of,
        edges: edges.edges,
        edge_index,
        patches: edges.patches,
        lane_count: state.lane_count(),
        max_edge_span: edges.max_span,
    }
}

#[cfg(test)]
#[path = "lanes_tests.rs"]
mod tests;
