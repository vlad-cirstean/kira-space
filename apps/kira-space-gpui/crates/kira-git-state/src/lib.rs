//! Git state of the open repos.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use gpui as _;
use kira_backend as _;
use kira_core as _;
use kira_query as _;
use serde as _;
use serde_json as _;

pub mod detail;
pub mod diff;
pub mod graph;
pub mod graph_order;
pub mod operation;
pub mod ref_name;
pub mod review_ranges;
pub mod search;
pub mod store;
pub mod worktree;
