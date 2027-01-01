//! The one queue of agent approvals and `ApprovalsService`. An owner keeps the answer semantics of
//! its kinds; the queue routes an answer to it. Payloads and options can hold statements and
//! temporary values: no log line takes more than a kind and a code.

#![forbid(unsafe_code)]

mod block;
mod service;

pub use block::BLOCK_KINDS;
pub use service::{ApprovalsService, Owner};
