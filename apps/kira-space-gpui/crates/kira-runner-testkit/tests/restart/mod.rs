//! Waiting on what a daemon says, and ending one in order so the next dial starts another.

use std::time::Duration;

use kira_base::clock::deadline;
use kira_runner_client::daemon::lock_free;
use kira_runner_testkit::client::wait_for;
use kira_runner_testkit::proc::Proc;
use tokio::time::sleep;

use crate::linked::linked;

const LIMIT: Duration = Duration::from_secs(20);

/// Polls `ok` until it holds.
pub(crate) async fn until(what: &str, mut ok: impl AsyncFnMut() -> bool) {
    let ends_at = deadline(LIMIT);
    while !ok().await {
        assert!(
            deadline(Duration::ZERO) < ends_at,
            "timed out waiting for {what}"
        );
        sleep(Duration::from_millis(5)).await;
    }
}

/// Has the daemon close itself. Every client of it must be closed, or it starts the next one.
pub(crate) async fn exit(proc: &Proc) {
    linked(&proc.transport(), "cli", async |conn| {
        conn.stop_all(Duration::from_secs(1), true)
            .await
            .expect("stop");
    })
    .await;
    wait_for(LIMIT, "the daemon to exit", || lock_free(&proc.state))
        .await
        .expect("daemon exit");
}
