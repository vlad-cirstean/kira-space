//! `daemon`: serves one state folder until a signal, its idle time or a client ends it.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use kira_runner_client::daemon::LOG_FILE;
use kira_runner_daemon::config::Config;
use kira_runner_daemon::server::{Server, StateLock, lock_state};
use tokio_util::sync::CancellationToken;

use crate::args::{self, Command};
use crate::signals::interruptible;
use crate::{FAILED, complain};

/// What `daemon --state <dir> [--idle <duration>]` asks for.
pub struct Args {
    pub state: PathBuf,
    /// None keeps the daemon's default.
    pub idle: Option<std::time::Duration>,
}

/// Reads a command line, argument zero included; `None` when it is no `daemon` command.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Option<Args> {
    match args::parse(args.into_iter().collect()) {
        Command::Daemon { state, idle } => Some(Args { state, idle }),
        _ => None,
    }
}

/// Serves until SIGINT, SIGTERM, `ended` or the daemon's own wish. `ended` is the caller's way
/// to stop it.
pub async fn serve(server: Server, ended: impl Future<Output = ()>) -> io::Result<()> {
    interruptible(async |cancel| {
        let stop = CancellationToken::new();
        let watched = async {
            tokio::select! {
                () = cancel.cancelled() => {}
                () = ended => {}
            }
            stop.cancel();
            std::future::pending::<()>().await;
        };
        tokio::select! {
            _ = server.run(&stop) => {}
            () = watched => {}
        }
    })
    .await
}

/// The folder's lock, or `None` when a daemon runs there: a racing second start leaves.
pub fn claim(args: &Args) -> io::Result<Option<StateLock>> {
    lock_state(&args.state)
}

pub(crate) async fn run(args: Args, version: &str) -> u8 {
    match serve_state(args, version).await {
        Ok(()) => 0,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            FAILED
        }
    }
}

async fn serve_state(args: Args, version: &str) -> io::Result<()> {
    let Some(lock) = claim(&args)? else {
        return Ok(());
    };
    // After the lock: only the serving daemon writes the log.
    let log = kira_log::Target::Rotating {
        path: args.state.join(LOG_FILE),
        max: kira_log::ROTATE_AT,
    };
    kira_log::init(log, false)?;
    kira_log::hook_panics();
    let mut config = Config::new(args.state, version.to_owned());
    if let Some(idle) = args.idle {
        config.idle_timeout = idle;
    }
    let server = Server::start(config, lock).await?;
    serve(server, std::future::pending()).await
}
