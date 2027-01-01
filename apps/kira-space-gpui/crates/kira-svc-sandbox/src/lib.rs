//! The sandbox of one agent run, from what its owner picked. Nothing here adds a rule the owner
//! did not ask for, and a run that asked for a sandbox never starts without it.

#![forbid(unsafe_code)]

pub mod denials;
pub mod enforcer;
mod error;
pub mod launch;
pub mod owner;
pub mod policy;
pub mod profile;
pub mod proxy;
pub mod runtime;
#[cfg(feature = "testkit")]
pub mod testkit;
pub mod watcher;

pub use error::SandboxError;

#[cfg(test)]
mod tests;
