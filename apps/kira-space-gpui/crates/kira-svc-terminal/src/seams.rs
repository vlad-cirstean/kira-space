//! What other parts of the program add to a terminal. Each is optional, and a terminal without one
//! takes the safe answer named at [`crate::Options`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_process::run::Env;
use kira_service::ServiceError;
use rustix::process::Pid;

use crate::args::Kind;
use crate::backend::{Backend, CloseCause, Size};

/// A launch that may run elsewhere.
#[derive(Clone, Copy, Debug)]
pub struct Launch<'a> {
    pub terminal_id: &'a str,
    pub kind: Kind,
    pub cwd: &'a Path,
    pub command: &'a str,
    /// The launch's own variables.
    pub env: &'a Env,
    pub size: Size,
}

/// A child another process holds.
pub struct Placed {
    pub backend: Arc<dyn Backend>,
    /// The shell's path where it runs.
    pub shell: String,
}

/// Where a launch runs.
pub trait Place: Send + Sync {
    /// `None` starts it here.
    fn backend<'a>(
        &'a self,
        launch: Launch<'a>,
    ) -> BoxFuture<'a, Option<Result<Placed, ServiceError>>>;

    /// An agent launch whose folder is in a host, so it is not looked up here.
    fn in_host(&self, terminal_id: &str) -> bool;
}

/// What an agent session is started with and told to.
pub trait AgentLaunch: Send + Sync {
    /// The command to run in place of `command`, with its variables.
    fn compose<'a>(
        &'a self,
        terminal_id: &'a str,
        cwd: &'a Path,
        command: &'a str,
    ) -> BoxFuture<'a, Result<(String, Env), ServiceError>>;

    /// A composed command runs; `pid` is `None` when not on this machine.
    fn started(&self, terminal_id: &str, pid: Option<Pid>);

    /// How a composed session ended.
    fn exited(&self, terminal_id: &str, code: i64, cause: CloseCause);

    /// Typed or pasted bytes, before the child gets them.
    fn input(&self, terminal_id: &str, data: &[u8]);

    /// Undoes [`AgentLaunch::compose`] for a terminal that never started.
    fn abort(&self, terminal_id: &str);
}

/// A stored script's run.
pub struct ScriptStart {
    pub run_id: String,
    pub cwd: PathBuf,
    pub command: String,
    pub env: Env,
}

/// Script launches: their records and how their terminals ended.
pub trait ScriptLaunch: Send + Sync {
    /// Loads the script and records a running run. `token` is a confirmed run dialog's.
    fn begin<'a>(
        &'a self,
        script_id: &'a str,
        terminal_id: &'a str,
        token: &'a str,
    ) -> BoxFuture<'a, Result<ScriptStart, ServiceError>>;

    /// Consumes an agent launch's single-use token and gives the variables held for it.
    fn begin_agent(
        &self,
        token: &str,
        command: &str,
        terminal_id: &str,
    ) -> Result<Env, ServiceError>;

    /// A run whose terminal never started.
    fn failed(&self, run_id: &str, why: &str);

    fn exited(&self, terminal_id: &str, code: i64, cause: CloseCause);

    /// Each chunk a script terminal shows. It must not block.
    fn output(&self, terminal_id: &str, data: &[u8]);
}

/// One other party that may take over an agent terminal's input and size from its window.
pub trait Arbiter: Send + Sync {
    fn opened(&self, terminal_id: &str, size: Size);

    /// Each chunk the terminal shows. It must not block.
    fn output(&self, terminal_id: &str, data: &[u8]);

    fn exited(&self, terminal_id: &str);

    fn allow_write(&self, terminal_id: &str) -> bool;

    /// Whether the window's size reaches the terminal. The arbiter records it either way.
    fn allow_resize(&self, terminal_id: &str, size: Size) -> bool;
}
