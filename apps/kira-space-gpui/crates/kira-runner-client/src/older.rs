//! Stops the daemons of versions older than a given one, which would else keep their agents over
//! an update for good.

use std::io;
use std::path::Path;
use std::time::Duration;

use backon::{BackoffBuilder as _, ConstantBuilder};
use kira_base::clock::deadline;
use kira_files::Service;
use kira_release::version::release_version;
use rustix::process::{Pid, Signal, kill_process};
use semver::Version;
use tokio::time::{sleep, timeout_at};
use tokio_util::sync::CancellationToken;

use crate::conn::Conn;
use crate::daemon::{STATE_FILE, lock_free};
use crate::error::Error;
use crate::launcher::{BIN_NAME, Daemon, Launcher, visit};

/// The first release with the Rust runner. Runners of older ones are stopped at the upgrade;
/// later patches keep their agents. Goes at the next minor version.
pub const FIRST_RUST: Version = Version::new(0, 4, 10);

/// How long a daemon has to answer, and how long a signalled one has to let go of its lock.
const ANSWER: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(25);
const STATE_MAX: u64 = 64 << 10;

/// Why a daemon was left running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopFailure {
    /// It did not answer, and its `state.json` names no process to signal.
    NoPid,
    /// The process its `state.json` names does not run that version's program.
    OtherProgram,
    /// The process list or the signal failed.
    System(io::ErrorKind),
    /// It still holds its lock after SIGKILL.
    StillRunning,
    Cancelled,
}

/// What became of one older daemon.
#[derive(Debug, PartialEq, Eq)]
pub struct Older {
    pub version: String,
    /// The sessions it stopped; `None` when it was killed without saying. `Some(0)` was idle.
    pub outcome: Result<Option<usize>, StopFailure>,
}

/// `None` for a name that is no release, such as a development build's.
pub fn release(name: &str) -> Option<Version> {
    release_version(&format!("v{}", name.strip_prefix('v').unwrap_or(name)))
}

impl Launcher {
    /// Ends every session of every running daemon of a release older than `below`, and the
    /// daemons. One that does not answer is signalled by the pid of its `state.json`, and only
    /// while it holds its lock and that process runs the version's own program:
    /// `<programs>/<version>/kira-runner`, in the version's state folder without `programs`.
    pub async fn stop_older(
        &self,
        cancel: &CancellationToken,
        below: &Version,
        grace: Duration,
        programs: Option<&Path>,
    ) -> Result<Vec<Older>, Error> {
        let mut stopped = Vec::new();
        for daemon in self.running()? {
            if release(&daemon.version).is_none_or(|version| version >= *below) {
                continue;
            }
            let folder = programs.unwrap_or(&self.home).join(&daemon.version);
            let program = folder.join(BIN_NAME);
            let outcome = self.stop_one(cancel, &daemon, &program, grace).await;
            tracing::info!(
                scope = "runner",
                version = %daemon.version,
                sessions = ?outcome,
                "stop an older runner"
            );
            stopped.push(Older {
                version: daemon.version,
                outcome,
            });
        }
        Ok(stopped)
    }

    async fn stop_one(
        &self,
        cancel: &CancellationToken,
        daemon: &Daemon,
        program: &Path,
        grace: Duration,
    ) -> Result<Option<usize>, StopFailure> {
        let stop_all = async |conn: Conn| conn.stop_all(grace, true).await;
        let options = self.options.clone();
        let limit = grace.saturating_add(ANSWER);
        let answered = visit(cancel, &daemon.dir, options, ANSWER, limit, stop_all).await;
        let sessions = answered.ok().map(|ids| ids.len());
        // The daemon closes after its answer.
        if sessions.is_some() && wait_free(cancel, &daemon.dir).await? {
            return Ok(sessions);
        }
        for signal in [Signal::TERM, Signal::KILL] {
            if cancel.is_cancelled() {
                return Err(StopFailure::Cancelled);
            }
            if lock_free(&daemon.dir) {
                return Ok(sessions);
            }
            if let Err(failure) = send(&daemon.dir, program, signal) {
                // It may have ended between the check above and the signal.
                return match lock_free(&daemon.dir) {
                    true => Ok(sessions),
                    false => Err(failure),
                };
            }
            if wait_free(cancel, &daemon.dir).await? {
                return Ok(sessions);
            }
        }
        Err(StopFailure::StillRunning)
    }
}

/// Signals the daemon of `dir`, after a check that the pid of its `state.json` still runs the
/// program at `program`.
fn send(dir: &Path, program: &Path, signal: Signal) -> Result<(), StopFailure> {
    let system = |error: io::Error| StopFailure::System(error.kind());
    let files = Service::host_private();
    let pid = files
        .read(&dir.join(STATE_FILE), STATE_MAX)
        .ok()
        .and_then(|(bytes, _)| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|state| i32::try_from(state.get("pid")?.as_i64()?).ok())
        // 0 is the caller's group and 1 is init.
        .filter(|pid| *pid > 1)
        .ok_or(StopFailure::NoPid)?;
    let program = files
        .resolve(program)
        .map_err(|_| StopFailure::OtherProgram)?;
    let runs_it = kira_os::procs::list()
        .map_err(system)?
        .iter()
        .any(|entry| entry.pid == pid && Path::new(&entry.exe) == program);
    let pid = Pid::from_raw(pid).ok_or(StopFailure::NoPid)?;
    if !runs_it {
        return Err(StopFailure::OtherProgram);
    }
    kill_process(pid, signal).map_err(|error| system(error.into()))
}

/// Whether the lock of `dir` came free within [`ANSWER`].
async fn wait_free(cancel: &CancellationToken, dir: &Path) -> Result<bool, StopFailure> {
    let mut waits = ConstantBuilder::new()
        .with_delay(POLL)
        .without_max_times()
        .build();
    let polled = async {
        while !lock_free(dir) {
            sleep(waits.next().unwrap_or(POLL)).await;
        }
    };
    tokio::select! {
        () = cancel.cancelled() => Err(StopFailure::Cancelled),
        freed = timeout_at(deadline(ANSWER), polled) => Ok(freed.is_ok()),
    }
}
