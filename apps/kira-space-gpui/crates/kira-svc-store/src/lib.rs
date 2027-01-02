//! The databases of the home: open, upgrade steps, the one connection and its statements.

#![forbid(unsafe_code)]

mod backup;
mod db;
mod error;
mod home;
mod last_valid;
mod maintenance;
mod migrate;
mod open;
mod sealed;
mod sql;
pub mod steps;
pub mod testkit;

pub use db::Db;
pub use error::{Error, Part};
pub use home::{OpenError, Request, ensure_layout, open_home, points};
pub use last_valid::LastValid;
pub use maintenance::reclaim;
pub use migrate::{check_version, migrate};
pub use open::{connect, stored_version};
pub use rusqlite::{Connection, Transaction};
pub use sealed::holds_sealed;
