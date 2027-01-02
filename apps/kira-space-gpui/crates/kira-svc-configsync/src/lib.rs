//! Config sync: the user's settings, prompts and repo settings shared through a Git repository.

#![forbid(unsafe_code)]

pub mod address;
pub mod apply;
mod coalesce;
pub mod entries;
pub mod error;
mod fetch;
pub mod gate;
pub mod journal;
pub mod manifest;
pub mod merge;
mod mirror;
pub mod modules;
pub mod plan;
pub mod repos;
pub mod rows;
pub mod schedule;
mod service;
pub mod settings;
pub mod state;
#[cfg(test)]
mod tests;
pub mod tree;
mod value;
pub mod words;

pub use mirror::Git;
pub use service::{ConfigSyncService, Options, ReviewWindows};
