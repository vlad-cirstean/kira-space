//! Azure Repos through `az` and its azure-devops extension.

mod client;
mod discovery;
mod errors;
mod links;
mod map;
mod provider;
mod remote;
mod runner;
mod setup;
#[cfg(test)]
mod tests;

pub use provider::{Azure, ID, Options};
pub use remote::HOST;
pub use runner::{ExecRunner, Runner};
