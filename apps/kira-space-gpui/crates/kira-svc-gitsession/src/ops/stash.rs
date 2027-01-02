use kira_git_porcelain::ops::{
    stash_apply_args, stash_branch_args, stash_drop_args, stash_pop_args, stash_push_args,
    stash_rev_parse_args,
};
use kira_svc_gitclient::Call;
use kira_wire::gitsession::OpRequest;

use super::Prepared;
use crate::checks::valid_arg;
use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::line;

pub(super) fn push(request: &OpRequest) -> Prepared {
    Prepared::run(stash_push_args(
        request.message.as_deref(),
        request.include_untracked,
        request.keep_index,
        &request.paths,
    ))
}

pub(super) fn apply(request: &OpRequest) -> Result<Prepared, GitError> {
    valid_arg("sha", &request.sha)?;
    Ok(Prepared::run(stash_apply_args(
        &request.sha,
        request.restore_index,
    )))
}

impl RepoEntry {
    /// Pop, drop and branch address a stash by position, so the position is checked against the
    /// commit right before.
    pub(super) async fn prepare_stash(
        &self,
        call: &Call,
        request: &OpRequest,
    ) -> Result<Prepared, GitError> {
        let index = request.index;
        if request.kind == "stashBranch" {
            valid_arg("branch", &request.branch)?;
        }
        let args = stash_rev_parse_args(index);
        let found = self.read_allowing(call, self.dir(), args, &[0, 1]).await?;
        if found.code != 0 || line(&found.stdout) != request.sha {
            return Ok(Prepared::refuse(
                "NotFound",
                format!(
                    "stash@{{{index}}} no longer matches the stash you selected — the list may \
                     have changed."
                ),
            ));
        }
        Ok(Prepared::run(match request.kind.as_str() {
            "stashPop" => stash_pop_args(index, request.restore_index),
            "stashDrop" => stash_drop_args(index),
            _ => stash_branch_args(&request.branch, index),
        }))
    }
}
