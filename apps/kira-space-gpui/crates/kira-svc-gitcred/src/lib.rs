//! Git's password prompts: the askpass broker a git child calls back to, the helper it runs, and
//! the relay that puts a prompt to a window.
//!
//! A typed answer goes only to git's own prompt: never logged, stored or put in an error. Kira
//! reads no credential helper, keychain or agent.

#![forbid(unsafe_code)]

mod broker;
mod helper;
mod prompt;
mod relay;
mod service;
mod wire;

pub use broker::{Broker, DEFAULT_TIMEOUT, Operation, Options, Server};
pub use helper::run_helper;
pub use prompt::{Answer, Prompter, Request, derive_masked, should_interpose};
pub use relay::Relay;
pub use service::GitCredentialService;
