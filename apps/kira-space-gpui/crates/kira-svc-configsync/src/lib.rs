//! Config sync: the user's settings, prompts and repo settings shared through a Git repository.

#![forbid(unsafe_code)]

pub mod address;
pub mod apply;
#[cfg(test)]
mod apply_tests;
pub mod entries;
pub mod error;
pub mod gate;
pub mod journal;
pub mod manifest;
pub mod merge;
pub mod modules;
pub mod plan;
#[cfg(test)]
mod recorded;
pub mod repos;
pub mod rows;
pub mod schedule;
pub mod sessions;
pub mod settings;
pub mod state;
pub mod tree;
mod value;
pub mod words;
