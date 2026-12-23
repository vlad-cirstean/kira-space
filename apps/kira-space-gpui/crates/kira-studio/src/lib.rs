//! Studio state: connections, the schema tree, SQL rules, the engine stream and its pages.

use async_channel as _;
// Declared ahead of their first use: Cargo denies an unused dependency.
use hmac as _;
use kira_i18n as _;
use regex as _;
use serde as _;
use sha2 as _;
use sqlformat as _;
use unicode_segmentation as _;

pub mod connections;
pub mod data;
pub mod engine;
pub mod frame;
pub mod gate;
pub mod page;
pub mod page_store;
pub mod sql;
pub mod stream;
pub mod tree;
pub mod view_op;

// `stream` reaches the backend through `kira-core`.
use kira_query as _;

pub use connections::Connections;
pub use engine::Engine;
pub use gate::ConnectionGate;
pub use page_store::PageStore;
