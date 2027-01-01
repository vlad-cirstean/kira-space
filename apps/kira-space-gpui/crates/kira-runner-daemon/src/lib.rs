//! The runner's daemon: it owns agent processes and keeps them over a restart of the desktop.

#![forbid(unsafe_code)]

pub mod attach;
pub mod config;
pub mod desk;
pub mod error;
pub mod hooks;
pub mod manager;
mod meta;
pub mod runtime;
pub mod session;
pub mod sink;
mod spawn;
mod tail;
