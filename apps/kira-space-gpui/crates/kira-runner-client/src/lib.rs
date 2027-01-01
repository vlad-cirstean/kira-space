//! The desktop's side of a runner: its link, sessions, files, git, MCP and start.
//!
//! No task is started here. What has background work returns one [`Driver`] that the caller runs.

#![forbid(unsafe_code)]

mod client;
mod conn;
pub mod daemon;
mod error;
mod files;
mod git;
mod launcher;
mod mcp;
mod older;
mod session;

pub use client::{Backoff, Client, Config, OnState, State};
pub use conn::{Conn, OnAsyncError, Options, PeerHandler, PeerStream, drive};
pub use error::{BoxError, DialError, Error};
pub use files::{Files, WatchStream};
pub use git::{LINK_GIT_ENV, PackConn, refuse, run_pack_bridge, serve_pack};
pub use kira_runner_proto::Driver;
pub use launcher::{BIN_NAME, Daemon, Launcher, LocalTransport, Version, visit};
pub use mcp::serve_mcp;
pub use older::{FIRST_RUST, Older, StopFailure, release};
pub use session::{Handler, Intercept, SeqStore, Session};
