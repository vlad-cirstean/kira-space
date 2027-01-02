//! Window rows, tab rows and the tab inbox.

#![forbid(unsafe_code)]

mod error;
mod inbox;
mod kind;
mod moves;
mod service;
mod sql;
mod tabs;
mod windowing;
pub mod windows;

pub use kind::is_session as is_session_kind;
pub use moves::validate_move;
pub use service::TabsService;
pub use tabs::{TabMove, connection_ids, forget_connections, list, move_rows, save, tab_ids};
pub use windowing::{DropAt, MoveTerminals, TabWindows};
