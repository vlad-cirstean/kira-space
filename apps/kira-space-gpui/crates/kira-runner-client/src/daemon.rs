//! What a client needs of a daemon's state folder: its file names, its socket and its start.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use backon::{BackoffBuilder as _, ConstantBuilder};
use kira_base::clock::deadline;
use kira_files::Service;
use kira_files::lock::try_lock;
use kira_process::start_detached;
use tokio::net::UnixStream;
use tokio::time::{sleep, timeout_at};
use tokio_util::sync::CancellationToken;

/// The unix socket, 0600.
pub const SOCK_FILE: &str = "sock";
/// Held by the one daemon of a state folder.
pub const LOCK_FILE: &str = "lock";
/// Pid, version and socket paths.
pub const STATE_FILE: &str = "state.json";
pub const LOG_FILE: &str = "runner.log";
/// Holds the socket's real path when [`SOCK_FILE`] would be too long for a unix socket.
pub const SOCK_PATH_FILE: &str = "sockpath";
pub const HOOKS_SOCK_FILE: &str = "hooks.sock";
/// Names the daemon's state folder in the environment of every child it starts.
pub const STATE_ENV: &str = "KIRA_RUNNER_STATE";

/// How long a started daemon has to listen.
pub const START_TIMEOUT: Duration = Duration::from_secs(10);
const START_POLL: Duration = Duration::from_millis(25);
/// Far above any unix socket path.
const SOCK_PATH_MAX: u64 = 4096;

/// Where the daemon of `state` listens.
pub fn sock_path(state: &Path) -> PathBuf {
    let moved = Service::host_private()
        .read(&state.join(SOCK_PATH_FILE), SOCK_PATH_MAX)
        .ok()
        .and_then(|(bytes, _)| String::from_utf8(bytes).ok())
        .map(|text| text.trim().to_owned())
        .filter(|path| !path.is_empty());
    match moved {
        Some(path) => path.into(),
        None => state.join(SOCK_FILE),
    }
}

/// Whether no daemon holds the lock of `state`. The probe's lock is dropped at once.
pub fn lock_free(state: &Path) -> bool {
    Service::host_private().mkdir_all(state).is_ok()
        && matches!(try_lock(&state.join(LOCK_FILE)), Ok(Some(_)))
}

/// Starts `exe daemon --state <state>` in a session of its own, so it outlives the caller. A
/// second daemon of one folder loses the lock and exits. Needs a tokio runtime.
pub fn start_process(exe: &Path, state: &Path) -> io::Result<()> {
    let argv: [OsString; 4] = [exe.into(), "daemon".into(), "--state".into(), state.into()];
    start_detached(&argv, None).map(drop)
}

/// Connects to the daemon of `state`. When nothing answers and its lock is free, `start` launches
/// one, and the socket is polled until it listens.
pub async fn dial_daemon(
    cancel: &CancellationToken,
    state: &Path,
    start: Option<&(dyn Fn() -> io::Result<()> + Send + Sync)>,
) -> io::Result<UnixStream> {
    let interrupted = || io::Error::new(io::ErrorKind::Interrupted, "context canceled");
    let dial = async || UnixStream::connect(sock_path(state)).await;
    let first = tokio::select! {
        () = cancel.cancelled() => return Err(interrupted()),
        first = dial() => first,
    };
    // Kept out of the polling future, which the deadline drops: the caller is told why.
    let mut last = match first {
        Ok(stream) => return Ok(stream),
        Err(error) => error,
    };
    if let Some(start) = start
        && lock_free(state)
    {
        start().map_err(|error| {
            io::Error::new(error.kind(), format!("start runner daemon: {error}"))
        })?;
    }
    let ends_at = deadline(START_TIMEOUT);
    let mut waits = ConstantBuilder::new()
        .with_delay(START_POLL)
        .without_max_times()
        .build();
    let polled = async {
        loop {
            sleep(waits.next().unwrap_or(START_POLL)).await;
            match dial().await {
                Ok(stream) => return stream,
                Err(error) => last = error,
            }
        }
    };
    let dialed = tokio::select! {
        () = cancel.cancelled() => return Err(interrupted()),
        dialed = timeout_at(ends_at, polled) => dialed,
    };
    dialed.map_err(|_| {
        let why = format!("runner daemon not reachable in 10s: {last}");
        io::Error::new(last.kind(), why)
    })
}
