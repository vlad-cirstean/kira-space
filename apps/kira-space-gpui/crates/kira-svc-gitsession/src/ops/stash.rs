use kira_git_porcelain::ops::{
    stash_apply_args, stash_branch_args, stash_drop_args, stash_pop_args, stash_push_args,
};
use kira_svc_gitclient::Output;
use kira_wire::gitsession::{OpError, OpRequest};

use super::{Prepared, Recheck, refusal};
use crate::checks::valid_arg;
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

/// Pop, drop and branch address a stash by position, so the write rechecks the commit there.
pub(super) fn by_position(request: &OpRequest) -> Result<Prepared, GitError> {
    let index = request.index;
    if request.kind == "stashBranch" {
        valid_arg("branch", &request.branch)?;
    }
    let mut prepared = Prepared::run(match request.kind.as_str() {
        "stashPop" => stash_pop_args(index, request.restore_index),
        "stashDrop" => stash_drop_args(index),
        _ => stash_branch_args(&request.branch, index),
    });
    prepared.recheck = Some(Recheck::Stash {
        index,
        sha: request.sha.clone(),
    });
    Ok(prepared)
}

/// The refusal when `found`, the `rev-parse` of `stash@{index}`, is not `sha`.
pub(super) fn moved(index: i64, sha: &str, found: &Output) -> Option<OpError> {
    (found.code != 0 || line(&found.stdout) != sha).then(|| {
        refusal(
            "NotFound",
            format!(
                "stash@{{{index}}} no longer matches the stash you selected — the list may have \
                 changed."
            ),
        )
    })
}
