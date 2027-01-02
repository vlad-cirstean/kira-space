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
mod tasks;
pub mod testkit;

pub use backup::FOLDER_TIME;
pub use db::Db;
pub use error::{Error, Part, StageError};
pub use home::{OpenError, Request, ensure_layout, lock_data, open_home, points};
pub use last_valid::LastValid;
pub use maintenance::reclaim;
pub use migrate::{Stages, check_version, migrate, migrate_staged};
pub use open::{connect, stored_version};
pub use rusqlite::{Connection, Transaction};
pub use sealed::holds_sealed;
pub use tasks::{ids, task_ids};
