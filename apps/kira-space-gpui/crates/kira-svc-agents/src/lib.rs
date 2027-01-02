//! The agent providers: what one agent CLI does, behind traits that name no agent, and the two
//! implementations.

#![forbid(unsafe_code)]

pub mod claude;
pub mod cut;
pub mod error;
pub mod headless;
pub mod hermetic;
pub mod hooks;
pub mod interactive;
pub mod lanes;
pub mod lookup;
pub mod mail_ref;
pub mod mcp;
pub mod opencode;
pub mod outcome;
pub mod provider;
pub mod registry;
mod roles;
pub mod sandbox;
pub mod service;
pub mod spawn;
pub mod user_servers;
