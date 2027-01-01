//! The Docker service's engine side: endpoint and client, reads over raw engine JSON, and the
//! decisions behind events, logs, stats, editing and restore.

#![forbid(unsafe_code)]

pub mod actions;
pub mod disk;
pub mod edit;
pub mod engine;
pub mod events;
pub mod frames;
pub mod origin;
pub mod raw;
pub mod resources;
pub mod restore;
pub mod stats;
