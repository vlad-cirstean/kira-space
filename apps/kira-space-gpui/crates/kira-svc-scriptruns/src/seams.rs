//! What script runs need from the rest of the program. Calls that return at once may block, so
//! async code makes them off the runtime's threads.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use jiff::ZonedDateTime;
use kira_base::mask::Masker;
use kira_svc_agentmcp::Grant;
use kira_svc_agentmcp::finish::Finish;
use kira_svc_agentmcp::tools::SpaceTools;
use kira_svc_agents::spawn::Reattachable;
use kira_svc_runner::launch::RunKind;
use kira_svc_scripts::model::StoreError;
use kira_wire::Secret;
use kira_wire::runoutcome::{Outcome, Source};
use kira_wire::scriptruns::{
    BranchChoice, LogChunk, LogPage, LogPush, Run, RunArgs, StartArgs, Started, TaskChoice,
};
use kira_wire::scripts::CustomScript;

use crate::error::RunError;
use crate::model::{Claim, Planned, RunMode};

/// Finished runs that a purge keeps.
pub const KEEP_FINISHED: usize = 500;
/// Newest log lines of one run that a store keeps.
pub const KEEP_LOG_LINES: usize = 5000;

pub const STATE_RUNNING: &str = "running";
pub const STATE_WAITING: &str = "waiting";

/// Which lines of a run's log: the newest `limit` when `from_end`, else the oldest; a non-empty
/// `contains` keeps case-sensitive substring matches.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogQuery<'a> {
    pub from_end: bool,
    pub limit: usize,
    pub contains: &'a str,
}

/// The picked lines oldest first, how many matched before the limit, and whether older lines were
/// dropped from the store.
#[derive(Clone, Debug, Default)]
pub struct LogSlice {
    pub chunks: Vec<LogChunk>,
    pub matched: usize,
    pub truncated: bool,
}

/// Which waiting runs a skip ends.
#[derive(Clone, Copy, Debug)]
pub enum Skip<'a> {
    Run(&'a str),
    Script(&'a str),
    All,
}

type Stored<T> = Result<T, StoreError>;

/// The run rows and their logs. A finished run's `state` is its outcome's status. A finish from a
/// restart marks the run to be offered again, and a smart one resumable.
pub trait RunStore: Send + Sync {
    fn insert(&self, run: &Run) -> Stored<()>;
    fn get(&self, id: &str) -> Stored<Option<Run>>;
    /// Newest first, as are the next two.
    fn list(&self, limit: usize) -> Stored<Vec<Run>>;
    fn list_by_task(&self, task_id: &str, limit: usize) -> Stored<Vec<Run>>;
    /// Running and waiting runs.
    fn live(&self) -> Stored<Vec<Run>>;
    /// The newest running or waiting run of a script other than `except`.
    fn active(&self, script_id: &str, except: &str) -> Stored<Option<Run>>;
    /// The newest running run of a script for this task and branch.
    fn running(&self, script_id: &str, task_id: &str, branch_id: &str) -> Stored<Option<Run>>;
    /// The newest running run of a script, whatever started it.
    fn running_script(&self, script_id: &str) -> Stored<Option<Run>>;
    /// Running runs of a normal script that own a terminal, oldest first.
    fn running_terminals(&self) -> Stored<Vec<Run>>;
    /// Oldest first.
    fn waiting(&self) -> Stored<Vec<Run>>;
    /// Turns a waiting run into a running one with what `run` resolved; false when it was already
    /// answered.
    fn begin_waiting(&self, id: &str, run: &Run) -> Stored<bool>;
    /// Ends the matched waiting runs as skipped and returns them.
    fn skip_waiting(
        &self,
        which: Skip<'_>,
        reason: &str,
        source: Source,
        now: i64,
    ) -> Stored<Vec<Run>>;
    /// Ends a running run; `None` when it is not running, as on a repeated exit.
    fn finish_by_run(&self, id: &str, outcome: &Outcome, now: i64) -> Stored<Option<Run>>;
    fn finish_by_terminal(
        &self,
        terminal_id: &str,
        outcome: &Outcome,
        now: i64,
    ) -> Stored<Option<Run>>;
    /// Ends every running run but those in `keep`.
    fn fail_running(&self, outcome: &Outcome, now: i64, keep: &[String]) -> Stored<Vec<Run>>;
    /// The runs to offer again; each is given once.
    fn take_restore(&self) -> Stored<Vec<String>>;
    /// The conversation to resume, once; `None` when taken or not resumable.
    fn take_resume(&self, id: &str) -> Stored<Option<String>>;
    /// Puts a taken resume back after a launch that never began.
    fn restore_resume(&self, id: &str, session_id: &str) -> Stored<()>;
    fn set_session_id(&self, id: &str, session_id: &str) -> Stored<()>;
    fn set_finish(&self, id: &str, finish: &Finish) -> Stored<()>;
    /// Reads and clears the finish call of a run.
    fn take_finish(&self, id: &str) -> Stored<Option<Finish>>;
    /// Keeps the newest [`KEEP_FINISHED`] finished runs and their logs.
    fn purge(&self) -> Stored<()>;
    /// Adds lines with `seq` set, keeping the newest [`KEEP_LOG_LINES`].
    fn append_logs(&self, run_id: &str, chunks: &[LogChunk]) -> Stored<()>;
    /// 0 when the run has no line.
    fn last_log_seq(&self, run_id: &str) -> Stored<i64>;
    fn query_log(&self, run_id: &str, query: LogQuery<'_>) -> Stored<LogSlice>;
    fn read_log(&self, run_id: &str, after_seq: i64) -> Stored<LogPage>;
}

#[derive(Debug)]
pub enum MaskError {
    /// A mask is sealed and does not open, so the run's output cannot be shown.
    Unreadable,
    Store(StoreError),
}

/// The sealed secret values of runs that outlive this process.
pub trait Masks: Send + Sync {
    fn seal(&self, run_id: &str, values: &[Secret]) -> Stored<()>;
    /// An empty masker when nothing is sealed.
    fn open(&self, run_id: &str) -> Result<Masker, MaskError>;
    fn drop_mask(&self, run_id: &str) -> Stored<()>;
    /// The runs that have a sealed mask.
    fn owners(&self) -> Stored<Vec<String>>;
}

/// The runner as background runs see it.
pub trait RunnerPlace: Send + Sync {
    /// A runner is there and a mask can be sealed for it.
    fn ready(&self) -> bool;
    /// The runner session of one run, keyed by its run id. `detach` says a cancelled run is a quit
    /// that leaves the child running; `on_gap` runs once when unread output was lost.
    fn run(
        &self,
        run_id: &str,
        kind: RunKind,
        detach: Box<dyn Fn() -> bool + Send + Sync>,
        on_gap: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<dyn Reattachable>;
    /// The port of the runner's proxy for smart runs' MCP; `None` when it does not answer.
    fn mcp_port(&self) -> BoxFuture<'_, Option<u16>>;
    /// The script runs whose session the runner still holds.
    fn held(&self) -> BoxFuture<'_, Vec<String>>;
    /// Forgets a run's session.
    fn drop_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, ()>;
}

/// What the board knows about a task, and about one of its branches when chosen.
#[derive(Clone, Debug, Default)]
pub struct TaskContext {
    pub task_id: String,
    pub task_title: String,
    /// `task` and `jira`; with a branch also `repo`, `branch`, `base` and `worktree`.
    pub vars: BTreeMap<String, String>,
    pub branches: Vec<BranchChoice>,
    /// The given branch, or the only enabled one.
    pub branch: Option<BranchChoice>,
    /// The existing path, else the predicted one.
    pub worktree: String,
    /// The worktree is made when the run starts.
    pub pending: bool,
    pub preparing: String,
}

/// The task board. A program without one has none, and then no run takes a task.
pub trait Tasks: Send + Sync {
    fn tasks(&self) -> Stored<Vec<TaskChoice>>;
    /// A non-empty `branch_id` picks that branch.
    fn context(&self, task_id: &str, branch_id: &str) -> Stored<TaskContext>;
    /// Makes a missing worktree and takes the board's claim, so the pipeline waits while the run
    /// works there.
    fn claim<'a>(
        &'a self,
        task_id: &'a str,
        branch_id: &'a str,
        script_name: &'a str,
    ) -> BoxFuture<'a, Stored<Claim>>;
    /// Why a smart run cannot claim the branch now, empty when it can.
    fn busy(&self, branch_id: &str) -> String;
    /// The `state` tool of a smart run on a task.
    fn tools(&self) -> Arc<dyn SpaceTools>;
}

/// A registered MCP grant. Dropping it keeps the grant, so a quit leaves a running agent its
/// token.
pub trait HeldGrant: Send + Sync {
    /// The config file the agent reads; a restored grant has none.
    fn config_path(&self) -> Option<&Path>;
    fn release(self: Box<Self>);
}

/// The MCP server smart runs report to.
pub trait Tools: Send + Sync {
    /// `None` when it does not serve.
    fn port(&self) -> Option<u16>;
    fn grant(&self, grant: Grant) -> Stored<Box<dyn HeldGrant>>;
    /// The stored grant of a run that an earlier process started.
    fn restore(&self, run_id: &str) -> Stored<Box<dyn HeldGrant>>;
}

/// The saved scripts.
pub trait Scripts: Send + Sync {
    fn get(&self, id: &str) -> Stored<Option<CustomScript>>;
    fn list(&self) -> Stored<Vec<CustomScript>>;
}

/// Who hears of a run.
pub trait Told: Send + Sync {
    fn changed(&self, run: &Run);
    /// Masked lines only.
    fn log(&self, push: LogPush);
    fn prompt_open(&self, run: &Run);
    fn prompt_closed(&self, run_id: &str);
    fn notify(&self, run: &Run);
    fn close_terminal(&self, terminal_id: &str);
}

/// The wall clock of schedules.
pub trait WallTimer: Send + Sync {
    fn now(&self) -> ZonedDateTime;
    fn after(&self, wait: Duration) -> BoxFuture<'static, ()>;
}

/// Why a due time did not start its script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missed {
    /// The program was asleep or busy at the due time.
    Late,
    /// The start of the due time before was still in progress.
    StartBusy,
}

/// What the scheduler asks of the rest.
pub trait Fire: Send + Sync {
    fn fire<'a>(&'a self, script_id: &'a str, due: ZonedDateTime) -> BoxFuture<'a, ()>;
    fn miss<'a>(&'a self, script_id: &'a str, due: ZonedDateTime, why: Missed)
    -> BoxFuture<'a, ()>;
    /// The script no longer has a schedule, for `reason`.
    fn retire<'a>(&'a self, script_id: &'a str, reason: &'a str) -> BoxFuture<'a, ()>;
}

/// What offers and resumes ask of planning and starting.
pub trait Replan: Send + Sync {
    fn plan(&self, args: RunArgs, mode: RunMode) -> BoxFuture<'_, Result<Planned, RunError>>;
    fn start(&self, args: StartArgs) -> BoxFuture<'_, Result<Started, RunError>>;
    /// Takes the branch claim the plan needs.
    fn claim<'a>(&'a self, planned: &'a mut Planned) -> BoxFuture<'a, Result<(), RunError>>;
    /// Starts a smart run that continues `planned.resume`.
    fn start_resumed(&self, planned: Planned) -> BoxFuture<'_, Result<Started, RunError>>;
}
