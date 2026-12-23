//! Studio state: connections, the schema tree, SQL rules, the engine stream and its pages.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use hmac as _;
use kira_backend as _;
use kira_core as _;
use kira_i18n as _;
use kira_query as _;
use regex as _;
use serde as _;
use sha2 as _;
use sqlformat as _;
use unicode_segmentation as _;

pub mod connections;
pub mod engine;
pub mod gate;
pub mod page_store;
pub mod sql;
pub mod tree;

pub use connections::Connections;
pub use engine::Engine;
pub use gate::ConnectionGate;
pub use page_store::PageStore;
