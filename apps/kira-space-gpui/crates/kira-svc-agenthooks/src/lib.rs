//! The hook endpoint of the providers on this machine, and what takes an event from it or from a
//! runner to its handler.

#![forbid(unsafe_code)]

pub mod delivery;
pub mod endpoint;
pub mod hub;
pub mod service;
pub mod usage;

#[cfg(test)]
mod tests;
