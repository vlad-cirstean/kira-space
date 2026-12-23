//! Board, sessions and agents state of the ADE.

// Declared ahead of their first use: Cargo denies an unused dependency.
#[cfg(test)]
use serde as _;

pub mod agents;
pub mod sessions;
