//! Board, sessions and agents state of the ADE.

// Declared ahead of their first use: Cargo denies an unused dependency.
#[cfg(test)]
use serde as _;

pub mod activity;
pub mod agents;
pub mod board;
pub mod dialog;
pub mod links;
pub mod repos;
pub mod sessions;
pub mod task_sessions;
pub mod turn;
