//! Commit graph layout: which lane and colour a row takes, and the edges between rows.

mod display_order;
pub mod geometry;
mod lanes;
mod layout_store;
mod row_plan;
mod row_slice;

pub use display_order::local_topo_order;
pub use lanes::{
    Edge, EdgePatch, Frontier, LayoutChunk, LayoutInput, PALETTE_SIZE, UNRESOLVED_ROW,
    layout_append,
};
pub use layout_store::{LayoutStore, OutOfOrderChunk};
pub use row_plan::{OTHER_GROUP_KEY, RowEntry, RowKind, RowPlan, TipRef, project_layout_input};
pub use row_slice::{NodeKind, RowSlice, row_slice};
