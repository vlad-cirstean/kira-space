//! The runner's daemon: it owns agent processes and keeps them over a restart of the desktop.

#![forbid(unsafe_code)]

pub mod attach;
pub mod config;
mod conn;
pub mod desk;
pub mod error;
pub mod files;
pub mod git;
pub mod hooks;
mod http;
pub mod manager;
pub mod mcp;
mod meta;
pub mod ops;
pub mod pack;
mod paths;
pub mod runtime;
pub mod server;
pub mod session;
pub mod sink;
mod spawn;
mod stop;
mod tail;
pub mod watch;
