//! The background fetch of one repository: silent, without credentials, and stopped by a failure
//! that waiting does not mend.

use std::sync::Arc;
use std::time::Duration;

use kira_base::sync::lock;
use kira_svc_oplog::{Origin, module, status, trigger};
use kira_wire::gitpreflight::AutoFetchStatus;
use kira_wire::gitrpc::RemoteRunParams;
use tokio_util::sync::CancellationToken;

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::subscriber::ChangeKind;

const LABEL: &str = "Auto-fetch";
const BACKOFF_CAP: Duration = Duration::from_secs(60 * 60);
const MAX_SHIFT: u32 = 16;

#[derive(Default)]
pub(crate) struct State {
    /// Set once a holder that is not quiet had the entry; it then stays for the entry's life.
    wanted: bool,
    /// Teardown's.
    disabled: bool,
    stopped: Option<AutoFetchStatus>,
    /// Failures in a row that may pass; a success, a stop or a re-arm forgets them.
    failures: u32,
    /// Ends the timer that runs.
    timer: Option<CancellationToken>,
}

/// How long to wait after `failures` failures in a row that may pass: doubled each time, to an
/// hour or the interval when that is longer.
fn backoff(interval: Duration, failures: u32) -> Duration {
    if failures == 0 {
        return interval;
    }
    let ceiling = interval.max(BACKOFF_CAP);
    let doubled = interval.checked_mul(1 << failures.min(MAX_SHIFT));
    doubled.map_or(ceiling, |wait| wait.min(ceiling))
}

fn minutes(count: i64) -> Option<Duration> {
    let count = u64::try_from(count).ok().filter(|&count| count > 0)?;
    Some(Duration::from_secs(count.saturating_mul(60)))
}

fn origin() -> Origin {
    Origin {
        module: module::GIT.to_owned(),
        trigger: trigger::AUTO.to_owned(),
        label: LABEL.to_owned(),
        background: true,
        ..Origin::default()
    }
}

enum Verdict {
    Fetched,
    /// Nothing was tried, which says nothing about the failures before.
    Skipped,
    Failed,
    Stop(String, String),
}

impl RepoEntry {
    pub(crate) fn want_auto_fetch(&self) {
        lock(&self.auto_fetch).wanted = true;
    }

    /// Starts the timer if it is wanted, none runs and the interval is not zero. The first fetch
    /// is a whole interval away, so it never competes with the first load.
    pub(crate) fn ensure_auto_fetch(self: &Arc<Self>) {
        let Some(interval) = minutes(self.wiring.settings.app().auto_fetch_minutes) else {
            return;
        };
        let timer = {
            let mut state = lock(&self.auto_fetch);
            let idle = state.wanted && !state.disabled && state.stopped.is_none();
            if !idle || state.timer.is_some() {
                return;
            }
            let timer = CancellationToken::new();
            state.timer = Some(timer.clone());
            timer
        };
        let entry = Arc::downgrade(self);
        let life = self.life().clone();
        self.spawn("git auto fetch", async move {
            let mut wait = interval;
            loop {
                tokio::select! {
                    biased;
                    () = timer.cancelled() => return,
                    () = life.cancelled() => return,
                    () = tokio::time::sleep(wait) => {}
                }
                let Some(entry) = entry.upgrade() else { return };
                let Some(interval) = minutes(entry.wiring.settings.app().auto_fetch_minutes) else {
                    // A later `ensure_auto_fetch` starts a new one.
                    lock(&entry.auto_fetch).timer = None;
                    return;
                };
                match entry.auto_fetch_once().await {
                    Verdict::Fetched => {
                        lock(&entry.auto_fetch).failures = 0;
                        wait = interval;
                    }
                    Verdict::Skipped => wait = interval,
                    Verdict::Failed => {
                        let mut state = lock(&entry.auto_fetch);
                        state.failures += 1;
                        wait = backoff(interval, state.failures);
                    }
                    Verdict::Stop(kind, message) => {
                        entry.stop_auto_fetch_for(kind, &message);
                        return;
                    }
                }
            }
        });
    }

    async fn auto_fetch_once(self: &Arc<Self>) -> Verdict {
        if self.repo.gate().writing() {
            return Verdict::Skipped;
        }
        let call = self.own_call(origin());
        let Some(remote) = self.default_remote(&call).await else {
            return Verdict::Skipped;
        };
        let params = RemoteRunParams {
            kind: "fetch".to_owned(),
            remote: remote.clone(),
            prune: true,
            ..RemoteRunParams::default()
        };
        let outcome: Result<_, GitError> = self.run_remote(&call, params, None).await;
        let (kind, message) = match outcome {
            _ if self.is_torn_down() => return Verdict::Skipped,
            Err(error) => ("Unknown".to_owned(), error.message().to_owned()),
            Ok(done) => match done.error {
                None => return Verdict::Fetched,
                Some(error) => (error.kind, error.message),
            },
        };
        match kind.as_str() {
            "OperationInProgress" | "Cancelled" => Verdict::Skipped,
            "NetworkFailed" | "LockHeld" => Verdict::Failed,
            // An unknown failure stops too: retrying without a word hides a real problem.
            _ => {
                let first = message.trim().lines().next().unwrap_or_default();
                Verdict::Stop(kind, format!("{remote}\n{first}"))
            }
        }
    }

    /// `message` is the remote and the failure's first line.
    fn stop_auto_fetch_for(&self, kind: String, message: &str) {
        let (remote, line) = message.split_once('\n').unwrap_or((message, ""));
        let at = kira_base::time::iso(self.clock().now().timestamp());
        {
            let mut state = lock(&self.auto_fetch);
            if state.disabled {
                return;
            }
            state.stopped = Some(AutoFetchStatus {
                state: "stopped".to_owned(),
                kind: kind.clone(),
                message: line.to_owned(),
                at,
            });
            state.timer = None;
            state.failures = 0;
        }
        if let Some(log) = self.log() {
            let said = match line {
                "" => format!("{remote}: {kind}"),
                line => format!("{remote}: {kind} — {line}"),
            };
            log.record(&origin(), self.meta("autoFetch"), status::ERROR, &said);
        }
        self.publish(ChangeKind::AutoFetch);
    }

    /// A successful fetch or pull the user asked for lifts a stop; nothing else does.
    pub(crate) fn rearm_auto_fetch(self: &Arc<Self>) {
        let lifted = {
            let mut state = lock(&self.auto_fetch);
            state.failures = 0;
            state.stopped.take().is_some()
        };
        if lifted {
            self.publish(ChangeKind::AutoFetch);
        }
        self.ensure_auto_fetch();
    }

    pub(crate) fn disable_auto_fetch(&self) {
        let mut state = lock(&self.auto_fetch);
        state.disabled = true;
        if let Some(timer) = state.timer.take() {
            timer.cancel();
        }
    }

    /// Why the background fetch stopped, `None` while it has not.
    pub fn auto_fetch_status(&self) -> Option<AutoFetchStatus> {
        lock(&self.auto_fetch).stopped.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::backoff;

    #[test]
    fn the_wait_doubles_to_an_hour_or_the_interval() {
        let minute = Duration::from_secs(60);
        assert_eq!(backoff(minute, 0), minute);
        assert_eq!(backoff(minute, 3), 8 * minute);
        assert_eq!(backoff(minute, 40), 60 * minute);
        assert_eq!(backoff(90 * minute, 2), 90 * minute);
    }
}
