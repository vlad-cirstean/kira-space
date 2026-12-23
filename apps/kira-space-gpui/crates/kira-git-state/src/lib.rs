//! Git state of the open repos.

// Declared ahead of their first use: Cargo denies an unused dependency.

pub mod client;
pub mod detail;
pub mod diff;
pub mod graph;
pub mod graph_order;
pub mod graph_stream;
pub mod graph_view;
pub mod notice;
pub mod operation;
pub mod ops;
pub mod packed_stream;
pub mod ref_name;
pub mod refs;
pub mod repo_settings;
pub mod review_ranges;
mod scope;
pub mod search;
pub mod store;
pub use scope::Done;
pub mod worktree;
