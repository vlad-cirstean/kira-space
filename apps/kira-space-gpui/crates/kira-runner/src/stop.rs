//! `stop`: ends every session of every running daemon under a home, and the daemons. With
//! `--below`, only those of older releases, as an update of a host does.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use kira_runner_client::{Conn, Launcher, StopFailure, visit};
use tokio_util::sync::CancellationToken;

use crate::args::Below;
use crate::list::{ANSWER, daemons};
use crate::{FAILED, complain, say};

/// What a daemon has to answer in, over the grace of its sessions.
const STOP_SLACK: Duration = Duration::from_secs(30);

pub(crate) async fn run(home: Option<PathBuf>, grace: Duration, below: Option<Below>) -> u8 {
    let done = match daemons(home) {
        Ok((launcher, _)) => match below {
            Some(below) => older(&launcher, grace, &below).await,
            None => all(&launcher, grace).await,
        },
        Err(error) => Err(error),
    };
    done.unwrap_or_else(|error| {
        complain(format_args!("kira-runner: {error}"));
        FAILED
    })
}

/// One line per daemon; the count is missing for one that was killed without saying it.
fn stopped(version: &str, sessions: Option<usize>) {
    let out = &mut io::stdout();
    match sessions {
        Some(sessions) => say(out, format_args!("{version}: stopped {sessions}")),
        None => say(out, format_args!("{version}: stopped")),
    }
}

async fn all(launcher: &Launcher, grace: Duration) -> io::Result<u8> {
    let cancel = CancellationToken::new();
    let mut code = 0;
    for daemon in launcher.running().map_err(io::Error::other)? {
        let stop_all = async |conn: Conn| conn.stop_all(grace, true).await;
        let limit = grace.saturating_add(STOP_SLACK);
        let options = launcher.options.clone();
        match visit(&cancel, &daemon.dir, options, ANSWER, limit, stop_all).await {
            Ok(sessions) => stopped(&daemon.version, Some(sessions.len())),
            Err(error) => {
                complain(format_args!("{}: {error}", daemon.version));
                code = FAILED;
            }
        }
    }
    Ok(code)
}

async fn older(launcher: &Launcher, grace: Duration, below: &Below) -> io::Result<u8> {
    let cancel = CancellationToken::new();
    let programs = below.programs.as_deref();
    let daemons = launcher
        .stop_older(&cancel, &below.version, grace, programs)
        .await
        .map_err(io::Error::other)?;
    let mut code = 0;
    for daemon in daemons {
        match daemon.outcome {
            Ok(sessions) => stopped(&daemon.version, sessions),
            Err(failure) => {
                complain(format_args!("{}: {}", daemon.version, why(failure)));
                code = FAILED;
            }
        }
    }
    Ok(code)
}

fn why(failure: StopFailure) -> String {
    match failure {
        StopFailure::NoPid => "did not answer and names no process".to_owned(),
        StopFailure::OtherProgram => {
            "did not answer and its process runs another program".to_owned()
        }
        StopFailure::System(kind) => format!("could not be signalled: {kind}"),
        StopFailure::StillRunning => "still runs after SIGKILL".to_owned(),
        StopFailure::Cancelled => "cancelled".to_owned(),
    }
}
