//! Studio state: connections, the schema tree, SQL rules, the engine stream and its pages.

use async_channel as _;
// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_i18n as _;
use regex as _;
use kira_query as _;
use serde as _;
use sqlformat as _;

pub mod connections;
pub mod data;
pub mod engine;
pub mod frame;
pub mod gate;
pub mod mask;
pub mod page;
pub mod page_store;
pub mod path;
pub mod pending;
pub mod search;
pub mod sql;
pub mod stream;
pub mod tree;
pub mod view_op;

pub use connections::Connections;
pub use engine::Engine;
pub use gate::ConnectionGate;
pub use page_store::PageStore;
