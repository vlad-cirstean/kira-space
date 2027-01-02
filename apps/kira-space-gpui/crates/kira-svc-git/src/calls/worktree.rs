use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_svc_gitsession::NewWorktree;
use kira_wire::bridge::{
    GIT_SERVICE_PREFLIGHT_WORKTREE_ADD, GIT_SERVICE_PREFLIGHT_WORKTREE_REMOVE,
    GIT_SERVICE_WORKTREE_LIST, GitPreflightWorktreeAddArgs, GitPreflightWorktreeRemoveArgs,
    GitWorktreeListArgs,
};
use kira_wire::gitpreflight::{WorktreeAddPreflight, WorktreeRemovePreflight};
use kira_wire::gitrpc::WorktreeListResult;

use crate::check::{nfc, require};
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_WORKTREE_LIST, list);
    to.method(GIT_SERVICE_PREFLIGHT_WORKTREE_ADD, preflight_add);
    to.method(GIT_SERVICE_PREFLIGHT_WORKTREE_REMOVE, preflight_remove);
}

async fn list(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitWorktreeListArgs,),
) -> Result<WorktreeListResult, ServiceError> {
    require("worktree.list", &[("repoId", &args.params.repo_id)])?;
    let (conn, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    let worktrees = entry
        .worktrees(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)?;
    Ok(WorktreeListResult { worktrees })
}

async fn preflight_add(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitPreflightWorktreeAddArgs,),
) -> Result<WorktreeAddPreflight, ServiceError> {
    let params = args.params;
    if params.repo_id.is_empty()
        || params.path.is_empty()
        || !matches!(
            params.mode.as_str(),
            "existingBranch" | "newBranch" | "detach"
        )
    {
        return Err(ServiceError::contract(
            "gitrpc: preflight.worktreeAdd: repoId, path and a valid mode are required",
        ));
    }
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let new = NewWorktree {
        path: nfc(&params.path),
        mode: params.mode,
        branch: params.branch,
        start_point: params.start_point,
    };
    entry
        .preflight_worktree_add(&GitService::call(&conn, ctx), &new)
        .await
        .map_err(error::git)
}

async fn preflight_remove(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitPreflightWorktreeRemoveArgs,),
) -> Result<WorktreeRemovePreflight, ServiceError> {
    let params = args.params;
    require(
        "preflight.worktreeRemove",
        &[("repoId", &params.repo_id), ("path", &params.path)],
    )?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    entry
        .preflight_worktree_remove(&GitService::call(&conn, ctx), &nfc(&params.path))
        .await
        .map_err(error::git)
}
