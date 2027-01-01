//! `pack-bridge`, the command of git's `ext::` URL on a host: git's pack protocol through the
//! daemon to the desktop.

use std::path::Path;

use kira_runner_client::daemon::sock_path;
use kira_runner_client::run_pack_bridge;
use kira_runner_proto::transport::UnixSocket;

use crate::signals::interruptible;
use crate::{FAILED, complain, home};

/// The socket of the daemon at `state`.
pub(crate) fn daemon_socket(state: &Path) -> UnixSocket {
    UnixSocket {
        path: sock_path(state),
    }
}

pub(crate) async fn run(service: &str, repo: &str, version: &str) -> u8 {
    let state = match home::helper_state(version) {
        Ok(state) => state,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            return FAILED;
        }
    };
    let protocol = std::env::var("GIT_PROTOCOL").unwrap_or_default();
    let bridged = interruptible(async |cancel| {
        run_pack_bridge(
            &cancel,
            &daemon_socket(&state),
            service,
            repo,
            &protocol,
            tokio::io::stdin(),
            tokio::io::stdout(),
        )
        .await
    })
    .await;
    let failed = match bridged {
        Ok(Ok(())) => return 0,
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    complain(format_args!("kira-runner pack-bridge: {failed}"));
    FAILED
}
