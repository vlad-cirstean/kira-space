//! `--stdio`: standard input and output bridged to the daemon's socket, byte for byte. The
//! handshake runs end to end between the far side and the daemon, and the agents live in the
//! daemon, so they outlive this process.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use kira_runner_client::daemon::{dial_daemon, start_process};
use tokio::io::AsyncWriteExt as _;
use tokio::net::UnixStream;
use tokio::time::timeout;

use crate::signals::interruptible;
use crate::{FAILED, complain, home};

/// After standard input ends, how long the daemon has to hang up.
const DRAIN: Duration = Duration::from_secs(2);

pub(crate) async fn run(state: Option<PathBuf>, version: &str) -> u8 {
    let bridged = async {
        let state = match state {
            Some(state) => state,
            None => home::default_state(version)?,
        };
        let exe = std::env::current_exe()?;
        interruptible(async |cancel| {
            let start = || start_process(&exe, &state);
            let daemon = dial_daemon(&cancel, &state, Some(&start)).await?;
            tokio::select! {
                () = cancel.cancelled() => Ok(()),
                piped = pipe(daemon) => piped,
            }
        })
        .await?
    };
    match bridged.await {
        Ok(()) => 0,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            FAILED
        }
    }
}

/// Ends when the daemon hangs up, or [`DRAIN`] after the input did. Not
/// `kira_runner_proto::relay`: that waits for both directions, and this side's input may stay open
/// after the daemon is gone.
async fn pipe(daemon: UnixStream) -> io::Result<()> {
    let (mut from_daemon, mut to_daemon) = daemon.into_split();
    let (mut input, mut output) = (tokio::io::stdin(), tokio::io::stdout());
    let out = tokio::io::copy(&mut from_daemon, &mut output);
    let into = async {
        let copied = tokio::io::copy(&mut input, &mut to_daemon).await;
        // The daemon may be gone already; the copy's answer is what counts.
        to_daemon.shutdown().await.ok();
        copied
    };
    tokio::pin!(out, into);
    let done = tokio::select! {
        out = &mut out => out.map(drop),
        into = &mut into => {
            timeout(DRAIN, out).await.ok();
            into.map(drop)
        }
    };
    match done {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        done => done,
    }
}
