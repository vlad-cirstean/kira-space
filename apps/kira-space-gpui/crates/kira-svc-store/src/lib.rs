//! The databases of the home: open, upgrade steps, the one connection and its statements.

#![forbid(unsafe_code)]

mod db;
mod error;
mod migrate;
mod open;
mod sql;
pub mod steps;
pub mod testkit;

pub use db::Db;
pub use error::{Error, Part};
pub use migrate::{check_version, migrate};
pub use open::{connect, stored_version};
pub use rusqlite::{Connection, Transaction};
