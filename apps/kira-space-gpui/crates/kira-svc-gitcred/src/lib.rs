//! Git's password prompts: the askpass broker a git child calls back to, and the helper it runs.
//!
//! A typed answer goes only to git's own prompt: never logged, stored or put in an error. Kira
//! reads no credential helper, keychain or agent.

#![forbid(unsafe_code)]

mod broker;
mod helper;
mod prompt;
mod wire;

pub use broker::{Broker, DEFAULT_TIMEOUT, Operation, Options, Server};
pub use helper::run_helper;
pub use prompt::{Answer, Prompter, Request, derive_masked, should_interpose};
