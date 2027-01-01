//! Docker hosts: what the desktop decides about them. The host record, the image layers, the
//! container and its runner, the state machine, git and task files inside a host. No task, clock,
//! database, socket or process here; the callers own those.

#![forbid(unsafe_code)]

pub mod bundle;
pub mod container;
pub mod git;
pub mod image;
pub mod live;
pub mod offline;
pub mod record;
pub mod ship;
pub mod state;
