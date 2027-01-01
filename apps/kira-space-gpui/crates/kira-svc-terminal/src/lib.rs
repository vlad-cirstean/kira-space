//! Terminals a window shows: what runs behind one, its output while it moves between windows, and
//! the open ones.
//!
//! No task or thread is started here. Each long job is a future the caller drives.

#![forbid(unsafe_code)]

pub mod args;
pub mod backend;
pub mod hold;
pub mod local;
pub mod registry;
pub mod session;
pub mod shell;
