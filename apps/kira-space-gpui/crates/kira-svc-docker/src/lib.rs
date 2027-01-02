//! The Docker service's engine side: endpoint and client, reads over raw engine JSON, and the
//! decisions behind events, logs, stats, editing and restore.

#![forbid(unsafe_code)]

pub mod actions;
mod detach;
pub mod disk;
pub mod edit;
pub mod engine;
pub mod events;
pub mod exec;
pub mod frames;
pub mod logs;
pub mod origin;
pub mod raw;
pub mod resources;
pub mod restore;
mod service;
pub mod stats;
mod streams;
pub mod watcher;

pub use service::{DockerService, Options};
