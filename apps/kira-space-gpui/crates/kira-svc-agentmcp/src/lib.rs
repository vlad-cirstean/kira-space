//! Kira's MCP server for agents.

#![forbid(unsafe_code)]

mod actions;
pub mod artifacts;
pub mod create_task;
pub mod finish;
pub mod grants;
mod handler;
pub mod http;
mod reply;
pub mod rows;
mod schema;
pub mod service;
pub mod space;
mod sql;
mod state;
mod steps;
pub mod tools;

pub use grants::{Grant, GrantError, GrantStore, Options, Persisted, Registered, Restored, Server};
pub use reply::{Item, Status};
pub use tools::{ToolCall, ToolContext, ToolError};
