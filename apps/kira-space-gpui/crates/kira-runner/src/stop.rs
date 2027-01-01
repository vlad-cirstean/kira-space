//! `stop`: ends every session of every running daemon under a home, and the daemons.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use kira_runner_client::{Conn, visit};
use tokio_util::sync::CancellationToken;

use crate::list::{ANSWER, daemons};
use crate::{FAILED, complain, say};

/// What a daemon has to answer in, over the grace of its sessions.
const STOP_SLACK: Duration = Duration::from_secs(30);

/// `keep` is a version whose daemon is left alone.
pub(crate) async fn run(home: Option<PathBuf>, grace: Duration, keep: Option<String>) -> u8 {
    let found = daemons(home).and_then(|(launcher, options)| {
        let running = launcher.running().map_err(io::Error::other)?;
        Ok((running, options))
    });
    let (running, options) = match found {
        Ok(found) => found,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            return FAILED;
        }
    };
    let cancel = CancellationToken::new();
    let mut code = 0;
    for daemon in running {
        if keep.as_ref() == Some(&daemon.version) {
            continue;
        }
        let stop_all = async |conn: Conn| conn.stop_all(grace, true).await;
        let limit = grace.saturating_add(STOP_SLACK);
        let options = options.clone();
        match visit(&cancel, &daemon.dir, options, ANSWER, limit, stop_all).await {
            Ok(sessions) => say(
                &mut io::stdout(),
                format_args!("{}: stopped {}", daemon.version, sessions.len()),
            ),
            Err(error) => {
                complain(format_args!("{}: {error}", daemon.version));
                code = FAILED;
            }
        }
    }
    code
}
