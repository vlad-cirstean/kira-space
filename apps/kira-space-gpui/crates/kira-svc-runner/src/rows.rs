//! The stored row of a session on a runner, which outlives the app.

use futures_util::future::BoxFuture;
use kira_runner_client::{BoxError, SeqStore};

/// The host of this machine's own runner.
pub const LOCAL_HOST_ID: &str = "local";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub session: String,
    pub host: String,
    /// The version of the daemon that holds the session.
    pub runner_version: String,
    /// `MODE_PTY` or `MODE_PIPE` of the protocol.
    pub mode: &'static str,
    /// The terminal id of an agent, the run id of a script or a run.
    pub owner: String,
}

/// The rows, and with them the last applied record of each session.
pub trait Rows: SeqStore {
    fn put(&self, row: Row) -> BoxFuture<'_, Result<(), BoxError>>;

    fn get<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<Option<Row>, BoxError>>;

    fn delete<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<(), BoxError>>;
}
