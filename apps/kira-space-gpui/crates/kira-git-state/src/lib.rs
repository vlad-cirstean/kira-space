//! Git state of the open repos.

// Declared ahead of their first use: Cargo denies an unused dependency.

pub mod client;
pub mod detail;
pub mod diff;
pub mod graph;
pub mod graph_order;
pub mod graph_stream;
pub mod graph_view;
pub mod operation;
pub mod packed_stream;
pub mod ref_name;
pub mod review_ranges;
pub mod search;
pub mod store;
pub mod worktree;
