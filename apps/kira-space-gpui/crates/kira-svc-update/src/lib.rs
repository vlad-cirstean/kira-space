//! Checks for a newer release and installs it. The installer runs in its own session and outlives
//! the app, which quits so that the bundle can be swapped.

#![forbid(unsafe_code)]

mod checker;
mod fetch;
mod installer;
mod service;

pub use service::{UpdateOptions, UpdateService};

#[cfg(test)]
mod tests;
