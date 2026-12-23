//! Git state of the open repos.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use gpui as _;
use kira_backend as _;
use kira_core as _;
use kira_i18n as _;
use kira_query as _;
use kira_wire as _;
use regex as _;
use serde as _;
use serde_json as _;

pub mod graph;
pub mod graph_order;
pub mod ref_name;
pub mod review_ranges;
pub mod store;
