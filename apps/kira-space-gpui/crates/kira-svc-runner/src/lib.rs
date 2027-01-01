//! Where an agent's terminals and headless runs live: on the runner of this machine or of a host.
//!
//! No task is started here, and no database, socket or process is opened: the runner client, the
//! session rows and the host are given by the caller.

#![forbid(unsafe_code)]

pub mod endpoint;
pub mod exit;
pub mod feed;
pub mod ladder;
pub mod launch;
pub mod place;
pub mod redraw;
pub mod rows;
pub mod runs;
pub mod session;
