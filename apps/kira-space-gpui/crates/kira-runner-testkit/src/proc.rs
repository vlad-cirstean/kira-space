//! A daemon as its own process, started by the real launcher, so that a kill -9 and the restart on
//! the next dial are the shipped path. And the process figures a leak check reads. Everything it
//! signals was read from its own state folder.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira_base::clock::deadline;
use kira_process::{Pid, Signal, signal_group};
use kira_runner_client::daemon::{STATE_FILE, lock_free};
use kira_runner_client::{Launcher, LocalTransport};
use nix::unistd::getpgid;
use rustix::process::kill_process;
use sysinfo::{ProcessStatus, ProcessesToUpdate, System};

use crate::client::{NAME, options, wait_for};
use crate::program::{Kind, runner};

const STOP_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);

/// Dropping it stops the daemon and kills every agent group it left. Close its clients first, or
/// they start a new daemon.
pub struct Proc {
    pub launcher: Launcher,
    /// The daemon's state folder.
    pub state: PathBuf,
    installed: PathBuf,
}

impl Proc {
    /// Installs the program of `kind` under `home`. The daemon starts on the first dial of
    /// [`Proc::transport`]. Options of a `SuitePeer` go into [`Proc::state`] before that.
    pub async fn new(home: &Path, kind: Kind) -> io::Result<Self> {
        let launcher = Launcher {
            home: home.to_owned(),
            version: NAME.to_owned(),
            source: runner(kind).await?,
            options: options(),
        };
        let installed = launcher.install().map_err(io::Error::other)?;
        let state = launcher.dir(NAME);
        Ok(Self {
            launcher,
            state,
            installed,
        })
    }

    /// Dials the daemon, starting one when none runs.
    pub fn transport(&self) -> LocalTransport {
        let installed = self.installed.clone();
        self.launcher.transport(std::future::ready(Ok(installed)))
    }

    /// The daemon's pid, from `state.json`.
    pub fn pid(&self) -> io::Result<i32> {
        daemon_pid(&self.state).ok_or_else(|| io::Error::other("state.json has no pid"))
    }

    /// kill -9 of the daemon, then waits until it let go of its lock. A client that redialled may
    /// have started a successor already, which then holds the lock under its own pid.
    pub async fn kill(&self) -> io::Result<()> {
        let pid = self.pid()?;
        signal(pid, Signal::KILL)?;
        wait_for(STOP_LIMIT, "the killed daemon to release its lock", || {
            lock_free(&self.state) || daemon_pid(&self.state).is_some_and(|now| now != pid)
        })
        .await
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        stop(&self.state);
    }
}

/// The daemon's pid, from the `state.json` of `state`.
pub fn daemon_pid(state: &Path) -> Option<i32> {
    read_pid(&state.join(STATE_FILE))
}

/// Ends the daemon of `state` by SIGTERM, then kills every agent group it left. Blocking.
pub fn stop(state: &Path) {
    let groups = pgids(state);
    // No daemon ever ran when there is no pid; one that ended by itself cannot be signalled.
    if let Some(pid) = daemon_pid(state)
        && !lock_free(state)
    {
        signal(pid, Signal::TERM).ok();
    }
    let ends_at = deadline(STOP_LIMIT);
    while !lock_free(state) && deadline(Duration::ZERO) < ends_at {
        std::thread::sleep(POLL);
    }
    for group in groups {
        kill_group(group);
    }
}

/// A pid that names one process: never 0, which is the caller's group, nor 1.
fn own(pid: i32) -> Option<Pid> {
    Pid::from_raw(pid).filter(|_| pid > 1)
}

fn signal(pid: i32, signal: Signal) -> io::Result<()> {
    let pid = own(pid).ok_or_else(|| io::Error::other(format!("not a pid to signal: {pid}")))?;
    Ok(kill_process(pid, signal)?)
}

/// kill -9 of an agent group.
pub fn kill_group(pgid: i32) {
    if let Some(pid) = own(pgid) {
        // A group that is empty already is what the caller wants.
        signal_group(pid, Signal::KILL).ok();
    }
}

fn read_pid(path: &Path) -> Option<i32> {
    let bytes = std::fs::read(path).ok()?;
    let document: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pid = i32::try_from(document.get("pid")?.as_i64()?).ok()?;
    (pid > 0).then_some(pid)
}

/// The bytes of every file under `dir`.
pub fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// The process group of a session's agent, from its `session.json`.
pub fn child_pgid(state: &Path, session: &str) -> Option<i32> {
    read_pid(&state.join("journal").join(session).join("session.json"))
}

/// The agent group of every session journal in `state`.
pub fn pgids(state: &Path) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir(state.join("journal")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| read_pid(&entry.path().join("session.json")))
        .collect()
}

fn processes() -> System {
    let mut system = System::new();
    system.refresh_processes(ProcessesToUpdate::All);
    system
}

/// Whether a live process, no zombie, belongs to group `pgid`.
pub fn group_alive(pgid: i32) -> bool {
    processes().processes().iter().any(|(pid, process)| {
        let group = i32::try_from(pid.as_u32())
            .ok()
            .and_then(|pid| getpgid(Some(nix::unistd::Pid::from_raw(pid))).ok());
        group.is_some_and(|group| group.as_raw() == pgid)
            && process.status() != ProcessStatus::Zombie
    })
}

/// Fails when one of the groups still has a live process after a grace period.
pub async fn no_stray_groups(groups: &[i32]) -> io::Result<()> {
    for &group in groups {
        let what = format!("process group {group} to empty");
        wait_for(STOP_LIMIT, &what, || !group_alive(group)).await?;
    }
    Ok(())
}

/// The resident set of a process in bytes.
pub fn rss(pid: i32) -> io::Result<u64> {
    let system = processes();
    u32::try_from(pid)
        .ok()
        .and_then(|pid| system.process(sysinfo::Pid::from_u32(pid)))
        .map(sysinfo::Process::memory)
        .ok_or_else(|| io::Error::other(format!("no process {pid}")))
}

/// The file descriptors this test process holds open.
pub fn open_fds() -> io::Result<usize> {
    Ok(std::fs::read_dir("/dev/fd")?.count())
}
