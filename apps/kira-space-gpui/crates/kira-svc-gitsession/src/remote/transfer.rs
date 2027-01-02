//! The git runs of one remote operation.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::sync::Arc;

use kira_git_porcelain::op_error::{classify_remote_error, remote_message};
use kira_git_porcelain::ops::{
    core_ask_pass_args, fetch_args, fetch_refspec_args, fetch_refspecs_args, merge_args,
    merge_ff_only_args, rebase_args,
};
use kira_git_porcelain::push::{
    delete_remote_branch_args, force_push_args, parse_push_porcelain, push_args, push_updates,
};
use kira_git_porcelain::ref_snapshot::{parse_ref_snapshot, ref_snapshot_args};
use kira_git_porcelain::review::is_ancestor_args;
use kira_svc_gitclient::{Call, Output, Spec, resolve_head};
use kira_wire::gitops::RefUpdate;
use kira_wire::gitpreflight::PullStrategy;
use kira_wire::gitrpc::RemoteRunParams;
use tokio_util::sync::CancellationToken;

use super::{Outcome, RemoteClient, RepoPrompter, refusal};
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::{line, unreadable};

pub(super) type OnProgress = Arc<dyn Fn(&[u8]) + Send + Sync>;

pub(super) struct Run<'a> {
    pub(super) entry: &'a Arc<RepoEntry>,
    /// Reads and the pull's write: a cancel leaves them running, so what landed is reported.
    pub(super) call: &'a Call,
    /// The transfer itself, which `cancel` ends.
    pub(super) spawn: &'a Call,
    pub(super) cancel: CancellationToken,
    pub(super) params: &'a RemoteRunParams,
    pub(super) client: &'a RemoteClient,
    pub(super) on_progress: Option<OnProgress>,
}

impl Run<'_> {
    /// One transfer, with the credential shim unless the user's own askpass wins. `None` when a
    /// cancel ended it without an output.
    async fn transfer(&self, args: Vec<OsString>) -> Result<Option<Output>, GitError> {
        let entry = self.entry;
        let mut env = Vec::new();
        // Held until the run ends: dropping it ends the prompts of this operation.
        let mut operation = None;
        if let (Some(broker), Some(prompter)) = (&entry.wiring.broker, &self.client.prompter)
            && broker.should_interpose(&self.core_ask_pass().await)
        {
            let summary = &entry.repo.identity.summary;
            let label = entry.dir().file_name().unwrap_or_default();
            let prompter = Arc::new(RepoPrompter {
                repo_id: summary.repo_id.clone(),
                repo_label: label.to_string_lossy().into_owned(),
                inner: prompter.clone(),
            });
            let registered = broker
                .operation(self.cancel.clone(), prompter)
                .map_err(|error| GitError::new(kira_wire::codes::INTERNAL, error.to_string()))?;
            env = broker.env();
            env.extend(registered.env());
            operation = Some(registered);
        }
        let on_stderr = self
            .on_progress
            .clone()
            .map(|emit| Box::new(move |chunk: &[u8]| emit(chunk)) as kira_svc_gitclient::OnStderr);
        let spec = Spec {
            dir: Some(entry.dir().clone()),
            args,
            env,
            on_stderr,
            session: true,
            ..Spec::default()
        };
        let result = entry.spawn_git(self.spawn, spec).await;
        drop(operation);
        match result {
            Ok(output) => Ok(Some(output)),
            Err(_) if self.cancel.is_cancelled() => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `core.askPass`, read once for the entry's life.
    async fn core_ask_pass(&self) -> String {
        let entry = self.entry;
        let read = entry.ask_pass.get_or_try_init(|| async {
            let args = core_ask_pass_args();
            let found = entry
                .read_allowing(self.call, entry.dir(), args, &[0, 1])
                .await?;
            Ok::<_, GitError>(match found.code {
                0 => line(&found.stdout),
                _ => String::new(),
            })
        });
        read.await.cloned().unwrap_or_default()
    }

    async fn refs(&self) -> Result<BTreeMap<String, String>, GitError> {
        let raw = self.entry.read_one(self.call, ref_snapshot_args()).await?;
        parse_ref_snapshot(&raw).map_err(unreadable)
    }

    /// What moved between two snapshots; `forced` when the old commit is no ancestor of the new.
    async fn moved(&self, before: &BTreeMap<String, String>) -> Result<Vec<RefUpdate>, GitError> {
        let after = self.refs().await?;
        let mut updates = Vec::new();
        for (name, to) in &after {
            let from = before.get(name);
            if from == Some(to) {
                continue;
            }
            let mut forced = false;
            if let Some(from) = from {
                let args = is_ancestor_args(from, to);
                let ancestor = self
                    .entry
                    .read_allowing(self.call, self.entry.dir(), args, &[0, 1])
                    .await?;
                forced = ancestor.code != 0;
            }
            updates.push(RefUpdate {
                r#ref: name.clone(),
                from: from.cloned(),
                to: Some(to.clone()),
                forced,
            });
        }
        let deleted = before.iter().filter(|(name, _)| !after.contains_key(*name));
        updates.extend(deleted.map(|(name, from)| RefUpdate {
            r#ref: name.clone(),
            from: Some(from.clone()),
            to: None,
            forced: false,
        }));
        Ok(updates)
    }

    fn may_cancel(&self) {
        self.entry.remote.set_killable(true);
        if let Some(op) = &self.call.op {
            let entry = Arc::downgrade(self.entry);
            op.set_cancel(move || entry.upgrade().is_some_and(|entry| entry.cancel_remote()));
        }
    }

    /// A fetch of `args`, and what it moved, cancelled or not.
    async fn fetching(&self, args: Vec<OsString>, what: &str) -> Result<Outcome, GitError> {
        let before = self.refs().await?;
        let output = self.transfer(args).await?;
        let updates = self.moved(&before).await?;
        let error = match output {
            _ if self.cancel.is_cancelled() => {
                Some(refusal("Cancelled", format!("the {what} was cancelled")))
            }
            Some(output) if output.code != 0 => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let kind = classify_remote_error("", &stderr);
                Some(refusal(kind, stderr.trim()))
            }
            _ => None,
        };
        Ok(Outcome { updates, error })
    }

    pub(super) async fn fetch(&self) -> Result<Outcome, GitError> {
        self.may_cancel();
        let params = self.params;
        let args = if self.client.refspecs.is_empty() {
            fetch_args(&params.remote, params.prune, params.prune_tags)
        } else {
            let refspecs: Vec<&str> = self.client.refspecs.iter().map(String::as_str).collect();
            fetch_refspecs_args(&params.remote, &refspecs)
        };
        self.fetching(args, "fetch").await
    }

    /// `push`, `forcePush` and `deleteRemoteBranch`, which may not be cancelled: the remote may
    /// have taken them.
    pub(super) async fn push(&self, forced_to: &str) -> Result<Outcome, GitError> {
        let params = self.params;
        let (remote, branch) = (&params.remote, &params.branch);
        let args = match params.kind.as_str() {
            "push" => {
                let to = match params.remote_branch.as_str() {
                    "" => {
                        self.entry
                            .upstream_branch(self.call, remote, branch)
                            .await?
                    }
                    named => named.to_owned(),
                };
                push_args(remote, branch, &to, params.set_upstream)
            }
            "forcePush" => force_push_args(remote, branch, forced_to, params.plain_force),
            _ => delete_remote_branch_args(remote, branch),
        };
        let Some(output) = self.transfer(args).await? else {
            return Ok(Outcome {
                updates: Vec::new(),
                error: Some(refusal("Cancelled", "the push was cancelled")),
            });
        };
        let statuses = parse_push_porcelain(&output.stdout);
        let updates = push_updates(&statuses);
        let error = if self.cancel.is_cancelled() {
            Some(refusal("Cancelled", "the push was cancelled"))
        } else if output.code == 0 {
            None
        } else {
            let reason = statuses
                .iter()
                .find(|status| status.flag == b'!' && !status.reason.is_empty())
                .map_or("", |status| &status.reason);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let kind = classify_remote_error(reason, &stderr);
            let mut error = refusal(kind, stderr.trim());
            if kind == "HookRejected" {
                error.remote_message =
                    Some(remote_message(&stderr)).filter(|text| !text.is_empty());
            }
            Some(error)
        };
        Ok(Outcome { updates, error })
    }

    /// Fetches the branch, then merges or rebases under a write permit, which nothing cancels.
    pub(super) async fn pull(&self) -> Result<Outcome, GitError> {
        self.may_cancel();
        let params = self.params;
        let (remote, branch) = (&params.remote, &params.branch);
        let from = self
            .entry
            .upstream_branch(self.call, remote, branch)
            .await?;
        let args = fetch_refspec_args(remote, &from, params.prune);
        let mut outcome = self.fetching(args, "pull").await?;
        if outcome.error.is_some() {
            return Ok(outcome);
        }
        self.entry.remote.set_killable(false);
        if let Some(op) = &self.call.op {
            op.clear_cancel();
        }

        let upstream = format!("refs/remotes/{remote}/{from}");
        let integrate = if params.strategy == PullStrategy::MERGE.0 {
            merge_args(&upstream)
        } else if params.strategy == PullStrategy::REBASE.0 {
            rebase_args(&upstream, params.rebase_merges)
        } else {
            merge_ff_only_args(&upstream)
        };
        let entry = self.entry;
        let _permit = entry.write_permit(self.call).await?;
        // The fetch may have run long: another window may have switched since.
        let runner = entry.repo.runner();
        let git = entry.repo.git();
        let head = resolve_head(self.call, runner.as_ref(), &git, entry.dir()).await?;
        if head.kind != "branch" || head.name != *branch {
            outcome.error = Some(refusal(
                "BranchChanged",
                format!("{branch} is no longer checked out — the pull was not applied"),
            ));
            return Ok(outcome);
        }
        let spec = entry.write_spec(entry.dir(), &integrate);
        let output = entry.spawn_git(self.call, spec).await?;
        if output.code != 0 {
            // A merge says its conflicts on standard output, a rebase on standard error.
            let said = format!(
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let kind = classify_remote_error("", &said);
            outcome.error = Some(refusal(kind, said.trim()));
        }
        Ok(outcome)
    }
}
