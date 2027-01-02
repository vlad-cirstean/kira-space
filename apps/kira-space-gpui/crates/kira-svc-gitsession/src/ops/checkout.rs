use kira_git_porcelain::ops::{
    auto_stash_message, stash_push_args, switch_args, switch_create_tracking_args,
    switch_detach_args,
};
use kira_svc_gitclient::Call;
use kira_wire::gitsession::OpRequest;

use super::Prepared;
use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::preflight::{describe_in_progress, dirty_paths, strip_remote_prefix};
use crate::refs::resolve_target;

impl RepoEntry {
    pub(super) async fn prepare_checkout(
        &self,
        call: &Call,
        request: &OpRequest,
    ) -> Result<Prepared, GitError> {
        valid_arg("target", &request.target)?;
        let discard = request.discard_local_changes;
        if request.auto_stash && discard {
            return Ok(Prepared::refuse(
                "Unknown",
                "Choose either discarding local changes or stashing them, not both.",
            ));
        }
        let refs = self.refs_snapshot(call).await?;
        let target = resolve_target(&refs, &request.target);
        let switch = if request.mode == "detach" || matches!(target.kind, "tag" | "sha") {
            switch_detach_args(&target.name, discard)
        } else if target.kind == "remoteBranch" {
            let branch = strip_remote_prefix(&target.name);
            switch_create_tracking_args(branch, &target.name, discard)
        } else {
            switch_args(&target.name, discard)
        };
        if !request.auto_stash {
            return Ok(Prepared::run(switch));
        }
        // `stash push` in a conflicted merge fails without a word.
        let (status, in_progress) = self.status_and_in_progress(call).await?;
        if let Some(operation) = in_progress {
            return Ok(Prepared::refuse(
                "OperationInProgress",
                format!(
                    "{} is in progress — finish or abort it before switching.",
                    describe_in_progress(&operation)
                ),
            ));
        }
        // The server's own status decides: a stale check could stash a clean tree.
        let dirty = dirty_paths(&status);
        if dirty.is_empty() {
            return Ok(Prepared::run(switch));
        }
        let untracked = dirty.iter().any(|path| !path.tracked);
        let message = auto_stash_message(&target.name);
        let stash = stash_push_args::<&str>(Some(&message), untracked, false, &[]);
        Ok(Prepared {
            argv: vec![stash, switch],
            auto_stash: true,
            ..Prepared::default()
        })
    }
}
