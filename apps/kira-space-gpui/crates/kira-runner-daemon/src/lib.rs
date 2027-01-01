//! The runner's daemon: it owns agent processes and keeps them over a restart of the desktop.

#![forbid(unsafe_code)]

pub mod config;
pub mod desk;
pub mod runtime;
pub mod sink;
