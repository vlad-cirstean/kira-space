//! Fetch, push and pull: one at a time per repository, outside the gate except for what a pull
//! writes.

mod preflight;
pub(crate) mod slot;
mod transfer;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_git_porcelain::progress::{ProgressParser, Throttle};
use kira_svc_gitclient::Call;
use kira_svc_gitcred::{Answer, Prompter, Request};
use kira_wire::codes;
use kira_wire::gitops::RefUpdate;
use kira_wire::gitrpc::RemoteRunParams;
use kira_wire::gitsession::{RemoteOpError, RemoteOpResult, RemoteProgress};

use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::oplog::finish;
use crate::preflight::match_protected_branch;

const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// The one who asked: hears the progress and answers the credential prompts. The app's own fetch
/// has none, so it is neither logged here nor able to ask.
#[derive(Clone, Default)]
pub struct RemoteClient {
    pub progress: Option<Arc<dyn Fn(RemoteProgress) + Send + Sync>>,
    pub prompter: Option<Arc<dyn Prompter>>,
    /// Fetch only: exactly these, without pruning.
    pub refspecs: Vec<String>,
}

/// Fills in which repository a prompt is for.
pub(crate) struct RepoPrompter {
    pub(crate) repo_id: String,
    pub(crate) repo_label: String,
    pub(crate) inner: Arc<dyn Prompter>,
}

impl Prompter for RepoPrompter {
    fn ask(&self, mut request: Request) -> futures_util::future::BoxFuture<'_, Option<Answer>> {
        request.repo_id.clone_from(&self.repo_id);
        request.repo_label.clone_from(&self.repo_label);
        self.inner.ask(request)
    }
}

/// What one transfer moved, and why it was refused.
#[derive(Default)]
struct Outcome {
    updates: Vec<RefUpdate>,
    error: Option<RemoteOpError>,
}

fn refusal(kind: &str, message: impl Into<String>) -> RemoteOpError {
    RemoteOpError {
        kind: kind.to_owned(),
        message: message.into(),
        remote_message: None,
    }
}

impl RepoEntry {
    /// `remote.cancel`: only a fetch, and the fetch of a pull, may be cancelled, as a remote may
    /// already have taken a push.
    pub fn cancel_remote(&self) -> bool {
        self.remote.try_cancel()
    }

    /// `remote.run`, in a task of its own. `client` is `None` for the app's own fetch.
    pub async fn run_remote(
        self: &Arc<Self>,
        call: &Call,
        params: RemoteRunParams,
        client: Option<RemoteClient>,
    ) -> Result<RemoteOpResult, GitError> {
        let (entry, call) = (self.clone(), call.clone());
        self.own_task("git remote", async move {
            let Some(client) = client else {
                return entry
                    .remote_op(&call, &params, &RemoteClient::default())
                    .await;
            };
            let call = entry.recorded(&call, &params.kind);
            let result = entry.remote_op(&call, &params, &client).await;
            finish(&call, &result);
            let moved = result.as_ref().is_ok_and(|done| done.ok);
            if moved && matches!(params.kind.as_str(), "fetch" | "pull") {
                entry.rearm_auto_fetch();
            }
            result
        })
        .await
    }

    async fn refused(&self, call: &Call, error: RemoteOpError) -> Result<RemoteOpResult, GitError> {
        let (_, in_progress) = self.status_and_in_progress(call).await?;
        Ok(RemoteOpResult {
            ok: false,
            error: Some(error),
            updates: Vec::new(),
            head: self.head(call).await?,
            in_progress,
        })
    }

    async fn remote_op(
        self: &Arc<Self>,
        call: &Call,
        params: &RemoteRunParams,
        client: &RemoteClient,
    ) -> Result<RemoteOpResult, GitError> {
        if !matches!(
            params.kind.as_str(),
            "fetch" | "push" | "pull" | "forcePush" | "deleteRemoteBranch"
        ) {
            return Err(GitError::new(
                codes::BAD_REQUEST,
                format!(
                    "gitsession: remote.run: unrecognised kind {:?}",
                    params.kind
                ),
            ));
        }
        // Checked before anything runs: each of these reaches git as an argument of its own.
        valid_arg("remote", &params.remote)?;
        let optional = [
            ("branch", &params.branch),
            ("remoteBranch", &params.remote_branch),
        ];
        for (field, value) in optional {
            if !value.is_empty() {
                valid_arg(field, value)?;
            }
        }
        for refspec in &client.refspecs {
            valid_arg("refspec", refspec)?;
        }
        let (child, cancel) = call.ctx.cancellable();
        let Some(_claimed) = self.remote.claim(cancel.clone()) else {
            let busy = refusal(
                "OperationInProgress",
                "another remote operation is already running on this repository",
            );
            return self.refused(call, busy).await;
        };
        // Declared after the claim, so dropped before it: a late cancel never hits the next run.
        let _cancellable = ClearCancel(call);
        // A claim after teardown's cancel would run a transfer nothing can end.
        if self.is_torn_down() {
            return Err(GitError::torn_down());
        }
        let spawn = Call {
            ctx: child,
            ..call.clone()
        };

        // Resolved once: the protection, the lease and the push must agree on the branch.
        let forced_to = match params.kind.as_str() {
            "forcePush" if !params.remote_branch.is_empty() => params.remote_branch.clone(),
            "forcePush" => {
                let (remote, branch) = (&params.remote, &params.branch);
                self.upstream_branch(call, remote, branch).await?
            }
            _ => params.branch.clone(),
        };
        if matches!(params.kind.as_str(), "forcePush" | "deleteRemoteBranch") {
            let protected = self.wiring.settings.app().protected_branches;
            if let Some(pattern) = match_protected_branch(&forced_to, &protected)
                && params.confirm_token != forced_to
            {
                let message = format!(
                    "{forced_to} is protected by {pattern:?} — type the branch name to confirm"
                );
                return self
                    .refused(call, refusal("ProtectedBranch", message))
                    .await;
            }
        }
        if params.kind == "forcePush" {
            let tip = self.remote_tip(call, &params.remote, &forced_to).await?;
            if tip != params.expected_remote_tip {
                let moved = refusal(
                    "LeaseViolation",
                    "the remote branch moved since this push was reviewed",
                );
                return self.refused(call, moved).await;
            }
        }

        // Every path from here may move refs, without waiting for the watcher.
        let stale = self.invalidate_on_drop();
        let on_progress = self.progress_sink(call, client);
        let run = transfer::Run {
            entry: self,
            call,
            spawn: &spawn,
            cancel,
            params,
            client,
            on_progress,
        };
        let outcome = match params.kind.as_str() {
            "fetch" => run.fetch().await?,
            "pull" => run.pull().await?,
            _ => run.push(&forced_to).await?,
        };
        drop(stale);
        let (_, in_progress, head) = self.read_back(call).await;
        Ok(RemoteOpResult {
            ok: outcome.error.is_none(),
            error: outcome.error,
            updates: outcome.updates,
            head,
            in_progress,
        })
    }

    /// Decodes git's standard error into progress of this repository, a few times a second.
    fn progress_sink(&self, call: &Call, client: &RemoteClient) -> Option<transfer::OnProgress> {
        let emit = client.progress.clone()?;
        let repo_id = self.repo.identity.summary.repo_id.clone();
        let ctx = call.ctx.clone();
        let state = Arc::new(Mutex::new((
            ProgressParser::default(),
            Throttle::new(PROGRESS_EVERY),
        )));
        Some(Arc::new(move |chunk: &[u8]| {
            let (parser, throttle) = &mut *lock(&state);
            parser.push(chunk, |progress| {
                if throttle.passes(&progress, ctx.clock()) {
                    emit(RemoteProgress {
                        repo_id: repo_id.clone(),
                        phase: progress.phase,
                        percent: progress.percent,
                        done: progress.done,
                        total: progress.total,
                        remote: progress.remote,
                    });
                }
            });
        }))
    }
}

/// Unregisters the record's cancel on every way out.
struct ClearCancel<'a>(&'a Call);

impl Drop for ClearCancel<'_> {
    fn drop(&mut self) {
        if let Some(op) = &self.0.op {
            op.clear_cancel();
        }
    }
}
