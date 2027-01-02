//! The operation log: origins, redaction, rows and the door operations.

#![forbid(unsafe_code)]

mod block;
mod log;
mod record;
mod redact;
mod service;
mod sql;
mod store;
mod writer;

pub use block::Retention;
pub use log::{BG_CAPACITY, FG_CAPACITY, Log, Op, Sink, StepRef, render_command, stderr_tail};
pub use record::{Meta, Origin, category, module, status, trigger};
pub use redact::{redact_argv, redact_json, redact_text};
pub use service::{Canceller, OpLogService};
pub use store::connection_ids;

#[cfg(test)]
mod tests;
