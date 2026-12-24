//! One row of the commit graph, painted: edges down the lanes and the commit's node.

mod paint;

pub use paint::{Colors, graph_cell, working_node};

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_core as _;
