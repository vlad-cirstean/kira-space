//! The cached change requests of hosted repositories.

#![forbid(unsafe_code)]

mod sql;
mod store;

pub use store::{Store, Stored, SyncState};
