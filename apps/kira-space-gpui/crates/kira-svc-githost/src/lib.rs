//! Code hosts: the provider contract, the registry, and the GitHub and Azure Repos providers. Every
//! host call is a start of `gh` or `az`; Kira reads and holds no credential of either.

#![forbid(unsafe_code)]

pub mod azure;
mod cli;
mod contract;
pub mod github;
pub mod links;
mod registry;
mod service;
mod status;
#[cfg(test)]
mod tests;

pub use cli::{CliOptions, SharedLocator};
pub use contract::*;
pub use registry::{Registry, SETTING_AUTO, SETTING_OFF};
pub use service::GitHostService;
pub use status::{Answer, Kind, Status};
