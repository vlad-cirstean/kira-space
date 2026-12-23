//! The loaded layout, answering which edges cross one row.

use super::{Edge, LayoutChunk, UNRESOLVED_ROW};

/// An edge spanning more rows than this sits in the block index; a shorter one is found by looking
/// back this far.
const LONG_EDGE_ROWS: u32 = 64;

#[derive(Debug, Default)]
pub struct LayoutStore {
    lane_of: Vec<u32>,
    color_of: Vec<u32>,
    /// In `from_row` order; the index is the edge's global one.
    edges: Vec<Edge>,
    /// `edges[starts[row]..starts[row + 1]]` leave `row`.
    starts: Vec<u32>,
    /// Edges of `edges` in the block index or still open.
    long: Vec<bool>,
    blocks: Vec<Vec<u32>>,
    open: Vec<u32>,
    lane_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfOrderChunk;

impl LayoutStore {
    pub fn row_count(&self) -> u32 {
        self.lane_of.len() as u32
    }

    pub fn lane_count(&self) -> u32 {
        self.lane_count
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn lane_of(&self, row: u32) -> u32 {
        self.lane_of[row as usize]
    }

    pub fn color_of(&self, row: u32) -> u32 {
        self.color_of[row as usize]
    }

    /// Refuses a chunk that does not continue the loaded rows, leaving the store as it was.
    pub fn append(&mut self, chunk: &LayoutChunk) -> Result<(), OutOfOrderChunk> {
        if chunk.from != self.row_count() {
            return Err(OutOfOrderChunk);
        }
        for patch in &chunk.patches {
            let index = patch.edge as usize;
            let Some(edge) = self.edges.get_mut(index) else {
                continue;
            };
            if let Some(to_lane) = patch.to_lane {
                edge.to_lane = to_lane;
            }
            if let Some(to_row) = patch.to_row {
                edge.to_row = to_row;
                self.close(patch.edge);
            }
        }
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        let base = self.edges.len() as u32;
        self.starts
            .extend(chunk.edge_index.iter().skip(1).map(|&at| base + at));
        for &edge in &chunk.edges {
            let index = self.edges.len() as u32;
            self.edges.push(edge);
            let open = edge.to_row == UNRESOLVED_ROW;
            let long = open || edge.to_row - edge.from_row > LONG_EDGE_ROWS;
            self.long.push(long);
            if open {
                self.open.push(index);
            } else if long {
                self.register(index);
            }
        }
        self.lane_of.extend_from_slice(&chunk.lane_of);
        self.color_of.extend_from_slice(&chunk.color_of);
        self.lane_count = self.lane_count.max(chunk.lane_count);
        Ok(())
    }

    /// An open edge learnt its far end.
    fn close(&mut self, index: u32) {
        let Some(at) = self.open.iter().position(|&i| i == index) else {
            return;
        };
        self.open.remove(at);
        let edge = self.edges[index as usize];
        if edge.to_row - edge.from_row > LONG_EDGE_ROWS {
            self.register(index);
        } else {
            self.long[index as usize] = false;
        }
    }

    fn register(&mut self, index: u32) {
        let edge = self.edges[index as usize];
        let last = (edge.to_row / LONG_EDGE_ROWS) as usize;
        if self.blocks.len() <= last {
            self.blocks.resize_with(last + 1, Vec::new);
        }
        for block in &mut self.blocks[(edge.from_row / LONG_EDGE_ROWS) as usize..=last] {
            block.push(index);
        }
    }

    /// Fills `out` with the edges painting in `row`, by the row they leave.
    pub fn segments_in_row(&self, row: u32, out: &mut Vec<Edge>) {
        out.clear();
        if row >= self.row_count() {
            return;
        }
        let covers =
            |e: &Edge| e.from_row <= row && (e.to_row == UNRESOLVED_ROW || row <= e.to_row);
        let first = self.starts[row.saturating_sub(LONG_EDGE_ROWS) as usize];
        let last = self.starts[row as usize + 1];
        out.extend(
            (first..last)
                .filter(|&i| !self.long[i as usize])
                .map(|i| self.edges[i as usize])
                .filter(covers),
        );
        let block = self.blocks.get((row / LONG_EDGE_ROWS) as usize);
        out.extend(
            block
                .into_iter()
                .flatten()
                .chain(&self.open)
                .map(|&i| self.edges[i as usize])
                .filter(covers),
        );
        out.sort_by_key(|e| e.from_row);
    }
}

#[cfg(test)]
#[path = "layout_store_tests.rs"]
mod tests;
