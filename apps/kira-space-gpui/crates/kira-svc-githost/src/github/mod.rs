//! GitHub and GitHub Enterprise through `gh`.

mod client;
mod discovery;
mod errors;
mod link;
mod pr;
mod provider;
mod remote;
mod review;
mod runner;
mod sync;

pub use provider::{GitHub, ID, Options};
pub use runner::{ExecRunner, RunError, RunOutput, Runner};

/// `gh`'s default sign-in host.
const PRIMARY_HOST: &str = "github.com";
