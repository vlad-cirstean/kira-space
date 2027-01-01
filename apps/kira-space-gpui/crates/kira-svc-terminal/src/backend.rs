//! The process side of a terminal: a child on this machine's PTY, or one another process holds.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use rustix::process::Pid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

/// Takes each chunk of output, never two at once. It must not block.
pub type OnData = Box<dyn FnMut(Bytes) + Send>;

pub trait Backend: Send + Sync {
    /// `None` when the child is not on this machine.
    fn pid(&self) -> Option<Pid>;

    /// A write can wait on a child that reads nothing; its caller drops it then.
    fn write(&self, data: Bytes) -> BoxFuture<'_, io::Result<()>>;

    fn resize(&self, size: Size) -> BoxFuture<'_, io::Result<()>>;

    /// The child's current folder; `None` when unknown.
    fn folder(&self) -> BoxFuture<'_, Option<PathBuf>>;

    /// Called once. Resolves when the child ended and its output is read.
    fn pump(&self, on_data: OnData) -> BoxFuture<'static, Exit>;

    /// Carries the stop out. Resolves when the child ended or the steps ran out.
    fn stop(&self, cause: CloseCause) -> BoxFuture<'_, ()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    /// -1 when a signal ended the child or its status is unknown; `error` says why it is unknown.
    Code { code: i64, error: String },
    /// This process let go of a child that keeps running, so the terminal's end is not the child's.
    Detached,
}

impl Exit {
    pub fn code(&self) -> i64 {
        match self {
            Self::Code { code, .. } => *code,
            Self::Detached => -1,
        }
    }

    /// Empty for a child's own exit.
    pub fn error(&self) -> &str {
        match self {
            Self::Code { error, .. } => error,
            Self::Detached => "terminal: detached from a running child",
        }
    }
}

/// Why a terminal is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseCause {
    /// Nobody closed it: the child ended by itself.
    #[default]
    None,
    User,
    Window,
    Quit,
}

/// How long a stop waits after the hang-up before it kills, and after the kill before it gives up.
#[derive(Clone, Copy, Debug)]
pub struct Timings {
    pub grace: Duration,
    pub kill_wait: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            grace: Duration::from_secs(2),
            kill_wait: Duration::from_secs(2),
        }
    }
}
