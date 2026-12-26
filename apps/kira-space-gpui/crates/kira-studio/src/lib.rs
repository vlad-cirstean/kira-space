//! Studio state: connections, the schema tree, SQL rules, the engine stream and its pages.

// Declared ahead of their first use: Cargo denies an unused dependency.
use jiff as _;
use serde as _;
use sqlformat as _;

pub mod api;
pub mod beautify;
pub mod celleditor;
pub mod committed;
pub mod connections;
pub mod console_defaults;
pub mod data;
pub mod definition;
pub mod document;
pub mod engine;
pub mod environments;
pub mod frame;
pub mod gate;
pub mod glossary;
pub mod mask;
pub mod objects;
pub mod page;
pub mod page_store;
pub mod path;
pub mod pending;
pub mod proof;
pub mod search;
pub mod shell_words;
pub mod sql;
pub mod stream;
pub mod tab_requests;
pub mod tree;
pub mod view_op;

pub use connections::Connections;
pub use engine::Engine;
pub use gate::ConnectionGate;
pub use page_store::PageStore;
