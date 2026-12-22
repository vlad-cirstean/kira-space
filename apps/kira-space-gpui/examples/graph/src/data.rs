//! Reads what `scripts/dump.ts` writes and finds the edges that paint in a row.

use anyhow::{Result, anyhow, ensure};
use gpui::SharedString;

/// An edge of this many rows or more sits in the coarse index; a shorter one is found by looking
/// back this far.
const LONG_ROWS: usize = 64;
/// A parent outside the data: the edge runs off the bottom.
const UNRESOLVED: u32 = u32::MAX;
const EDGE_WORDS: usize = 6;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Commit,
    Merge,
    Stash,
}

pub(crate) struct Row {
    pub lane: u32,
    pub color: u32,
    pub kind: Kind,
    pub head: bool,
    pub subject: SharedString,
    pub author: SharedString,
    pub date: SharedString,
}

#[derive(Clone, Copy)]
pub(crate) struct Edge {
    pub from_row: u32,
    pub to_row: u32,
    pub from_lane: u32,
    pub to_lane: u32,
    pub color: u32,
    pub run_lane: u32,
}

impl Edge {
    fn covers(&self, row: u32) -> bool {
        row >= self.from_row && row <= self.to_row
    }

    fn long(&self) -> bool {
        self.to_row == UNRESOLVED || (self.to_row - self.from_row) as usize >= LONG_ROWS
    }
}

pub(crate) struct Graph {
    pub rows: Vec<Row>,
    pub lanes: u32,
    /// Sorted by `from_row`.
    edges: Vec<Edge>,
    /// `edges[starts[row]..starts[row + 1]]` begin at `row`.
    starts: Vec<u32>,
    /// Long edges crossing each block of `LONG_ROWS` rows.
    blocks: Vec<Vec<u32>>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(n <= self.0.len(), "file is cut short");
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn text(&mut self) -> Result<SharedString> {
        let n = self.u32()? as usize;
        Ok(String::from_utf8_lossy(self.bytes(n)?).into_owned().into())
    }
}

impl Graph {
    pub(crate) fn parse(file: &[u8]) -> Result<Self> {
        let mut r = Reader(file);
        ensure!(r.bytes(4)? == b"KGR1", "not a graph dump");
        let row_count = r.u32()? as usize;
        let lanes = r.u32()?;
        let edge_count = r.u32()? as usize;
        let mut words = r
            .bytes(edge_count * EDGE_WORDS * 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b));
        let mut word = || words.next().ok_or_else(|| anyhow!("edge is cut short"));
        let mut edges = Vec::with_capacity(edge_count);
        for _ in 0..edge_count {
            // The order of `LayoutChunk.edges` (git-core `graph/types.ts`).
            edges.push(Edge {
                from_row: word()?,
                to_row: word()?,
                from_lane: word()?,
                to_lane: word()?,
                color: word()?,
                run_lane: word()?,
            });
        }
        let mut rows = Vec::with_capacity(row_count);
        for _ in 0..row_count {
            let (lane, color, kind, head) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
            rows.push(Row {
                lane,
                color,
                kind: match kind {
                    0 => Kind::Commit,
                    1 => Kind::Merge,
                    _ => Kind::Stash,
                },
                head: head != 0,
                subject: r.text()?,
                author: r.text()?,
                date: r.text()?,
            });
        }

        let mut starts = vec![0u32; row_count + 1];
        let mut blocks = vec![Vec::new(); row_count.div_ceil(LONG_ROWS)];
        for (i, edge) in edges.iter().enumerate() {
            let from = edge.from_row as usize;
            ensure!(from < row_count, "edge starts below the last row");
            starts[from + 1] += 1;
            if edge.long() {
                let to = (edge.to_row as usize).min(row_count - 1);
                for block in &mut blocks[from / LONG_ROWS..=to / LONG_ROWS] {
                    block.push(i as u32);
                }
            }
        }
        for row in 0..row_count {
            starts[row + 1] += starts[row];
        }
        Ok(Self {
            rows,
            lanes,
            edges,
            starts,
            blocks,
        })
    }

    /// Fills `out` with every edge painting in `row`'s band.
    pub(crate) fn edges_in(&self, row: usize, out: &mut Vec<Edge>) {
        out.clear();
        let at = row as u32;
        let first = self.starts[row.saturating_sub(LONG_ROWS - 1)] as usize;
        let last = self.starts[row + 1] as usize;
        out.extend(
            self.edges[first..last]
                .iter()
                .filter(|e| !e.long() && e.covers(at)),
        );
        out.extend(
            self.blocks[row / LONG_ROWS]
                .iter()
                .map(|&i| self.edges[i as usize])
                .filter(|e| e.covers(at)),
        );
    }
}
