//! The local operations: prepared from the request, then run as one write.

mod branch;
mod checkout;
mod stash;
mod worktree;

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use kira_git_porcelain::op_error::classify_op_error;
use kira_git_porcelain::status::StatusResult;
use kira_svc_gitclient::{Call, short_sha};
use kira_wire::codes;
use kira_wire::gitsession::{OpError, OpRequest, OpResult};

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, words};
use crate::oplog::finish;
use crate::preflight::unmerged_paths;

use worktree::MoveAside;
pub use worktree::{TRASH_KEEP_MARKER, remove_blocked};

/// What only a caller inside the app asks; the wire has no field for it.
#[derive(Clone, Debug, Default)]
pub struct OpExtras {
    /// `branchRename`: drops the new name's tracking ref.
    pub unset_upstream: bool,
    /// `worktreeRemove`: the folder moves here first, so git removes only its entry and the caller
    /// deletes the folder outside the gate.
    pub move_aside_to: Option<PathBuf>,
}

/// The git runs of one operation, or the refusal before any.
#[derive(Default)]
struct Prepared {
    argv: Vec<Vec<OsString>>,
    refused: Option<OpError>,
    /// The first run stashes the local changes.
    auto_stash: bool,
    /// What a failure after the first run leaves done.
    partial_note: Option<String>,
    move_aside: Option<MoveAside>,
}

impl Prepared {
    fn run(argv: Vec<OsString>) -> Self {
        Self {
            argv: vec![argv],
            ..Self::default()
        }
    }

    fn refuse(kind: &str, message: impl Into<String>) -> Self {
        Self {
            refused: Some(refusal(kind, message)),
            ..Self::default()
        }
    }
}

fn refusal(kind: &str, message: impl Into<String>) -> OpError {
    OpError {
        kind: kind.to_owned(),
        message: message.into(),
    }
}

/// A conflicting pop or apply says nothing on stderr, so the status read after it decides.
fn reclassify_stash(mut error: OpError, status: &StatusResult) -> OpError {
    if error.kind == "UntrackedWouldBeOverwritten" {
        error.kind = "StashUntrackedCollision".to_owned();
    } else if !unmerged_paths(status).is_empty() {
        return refusal(
            "StashConflict",
            "The stash was applied with conflicts and has been kept.",
        );
    }
    error
}

impl RepoEntry {
    /// `op.run`. The write runs in a task of its own: a caller that leaves must not kill git
    /// halfway.
    pub async fn run_op(
        self: &Arc<Self>,
        call: &Call,
        request: OpRequest,
    ) -> Result<OpResult, GitError> {
        self.run_op_with(call, request, OpExtras::default()).await
    }

    pub async fn run_op_with(
        self: &Arc<Self>,
        call: &Call,
        request: OpRequest,
        extras: OpExtras,
    ) -> Result<OpResult, GitError> {
        let (entry, call) = (self.clone(), call.clone());
        self.own_task("git op", async move {
            let call = entry.recorded(&call, &request.kind);
            let result = entry.operate(&call, &request, extras).await;
            let failed = result.as_ref().ok().and_then(|done| done.error.as_ref());
            finish(
                call.op.as_deref(),
                failed.map(|e| (e.kind.as_str(), e.message.as_str())),
                result.as_ref().err(),
            );
            result
        })
        .await
    }

    async fn prepare(
        &self,
        call: &Call,
        request: &OpRequest,
        extras: OpExtras,
    ) -> Result<Prepared, GitError> {
        match request.kind.as_str() {
            "checkout" => self.prepare_checkout(call, request).await,
            "branchCreate" => branch::create(request),
            "branchDelete" => branch::delete(request),
            "branchRename" => branch::rename(request, extras.unset_upstream),
            "tagCreate" => branch::tag_create(request),
            "tagDelete" => branch::tag_delete(request),
            "stashPush" => Ok(stash::push(request)),
            "stashApply" => stash::apply(request),
            "stashPop" | "stashDrop" | "stashBranch" => self.prepare_stash(call, request).await,
            "worktreeAdd" => self.prepare_worktree_add(call, request).await,
            "worktreeRemove" => {
                let to = extras.move_aside_to;
                self.prepare_worktree_remove(call, request, to).await
            }
            kind => Err(GitError::new(
                codes::UNKNOWN_METHOD,
                format!("gitsession: op.run: {kind} is not served yet"),
            )),
        }
    }

    async fn operate(
        &self,
        call: &Call,
        request: &OpRequest,
        extras: OpExtras,
    ) -> Result<OpResult, GitError> {
        let mut prepared = self.prepare(call, request, extras).await?;
        if let Some(error) = prepared.refused.take() {
            let (_, in_progress) = self.status_and_in_progress(call).await?;
            return Ok(OpResult {
                ok: false,
                error: Some(error),
                head: self.head(call).await?,
                in_progress,
            });
        }
        // Dropped on every way out once a write was tried: a half done write changes as much.
        let _stale = self.invalidate_on_drop();
        let (mut error, failed_at) = self.write(call, &prepared).await?;
        if let Some(error) = &mut error
            && failed_at > 0
        {
            if prepared.auto_stash {
                error.message.push_str(&self.auto_stash_note(call).await);
            } else {
                let note = prepared.partial_note.as_deref();
                error.message.push(' ');
                error.message.push_str(
                    note.unwrap_or("Earlier steps of this operation were already applied."),
                );
            }
        }
        // The write happened, so a failed read of what it left is no failure of the operation.
        let (status, in_progress) = match self.status_and_in_progress(call).await {
            Ok((status, in_progress)) => (Some(status), in_progress),
            Err(error) => {
                tracing::warn!(scope = "gitsession", %error, "read-back after a write failed");
                (None, None)
            }
        };
        let head = match self.head(call).await {
            Ok(head) => head,
            Err(error) => {
                tracing::warn!(scope = "gitsession", %error, "head read-back after a write failed");
                self.last_head()
            }
        };
        if matches!(request.kind.as_str(), "stashApply" | "stashPop")
            && let Some(status) = &status
        {
            error = error.map(|error| reclassify_stash(error, status));
        }
        Ok(OpResult {
            ok: error.is_none(),
            error,
            head,
            in_progress,
        })
    }

    /// Every run under one write permit, up to the first failure, whose index comes with it.
    async fn write(
        &self,
        call: &Call,
        prepared: &Prepared,
    ) -> Result<(Option<OpError>, usize), GitError> {
        let _permit = self.write_permit(call).await?;
        let moved = match &prepared.move_aside {
            Some(plan) => match self.move_aside(call, plan).await {
                Ok(moved) => moved,
                Err(refused) => return Ok((Some(refused), 0)),
            },
            None => None,
        };
        let mut outcome = Ok((None, 0));
        for (index, argv) in prepared.argv.iter().enumerate() {
            let spec = self.write_spec(self.dir(), argv);
            let run = self.spawn_git(call, spec).await;
            let output = match run {
                Ok(output) if !call.ctx.is_cancelled() => output,
                Ok(output) => {
                    outcome = Err(kira_svc_gitclient::checked(call, argv, Ok(output))
                        .err()
                        .map_or_else(GitError::torn_down, GitError::from));
                    break;
                }
                Err(error) => {
                    outcome = Err(error);
                    break;
                }
            };
            if output.code != 0 {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let kind = classify_op_error(&stderr);
                outcome = Ok((Some(refusal(kind, stderr.trim())), index));
                break;
            }
        }
        if let Some(moved) = moved
            && !matches!(outcome, Ok((None, _)))
        {
            moved.undo(call).await;
        }
        outcome
    }

    async fn auto_stash_note(&self, call: &Call) -> String {
        let args = words(&["rev-parse", "-q", "--verify", "refs/stash"]);
        let sha = match self.read_one(call, args).await {
            Ok(raw) => line(&raw),
            Err(_) => return String::new(),
        };
        if sha.is_empty() {
            return String::new();
        }
        let short = short_sha(&sha);
        format!(
            " Your local changes were stashed as {short} (stash@{{0}}) before the switch failed — \
             see stash.list."
        )
    }
}
