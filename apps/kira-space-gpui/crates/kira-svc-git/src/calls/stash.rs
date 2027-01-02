use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::bridge::{
    GIT_SERVICE_PREFLIGHT_STASH_BRANCH, GIT_SERVICE_STASH_LIST, GIT_SERVICE_STASH_SHOW,
    GitPreflightStashBranchArgs, GitStashListArgs, GitStashShowArgs,
};
use kira_wire::gitpreflight::StashBranchPreflight;
use kira_wire::gitrpc::StashListResult;
use kira_wire::gitsession::StashShowResult;

use crate::check::require;
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_STASH_LIST, list);
    to.method(GIT_SERVICE_STASH_SHOW, show);
    to.method(GIT_SERVICE_PREFLIGHT_STASH_BRANCH, preflight_branch);
}

async fn list(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitStashListArgs,),
) -> Result<StashListResult, ServiceError> {
    require("stash.list", &[("repoId", &args.params.repo_id)])?;
    let (conn, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    let entries = entry
        .stash_list(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)?;
    Ok(StashListResult { entries })
}

async fn show(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitStashShowArgs,),
) -> Result<StashShowResult, ServiceError> {
    let params = args.params;
    require(
        "stash.show",
        &[("repoId", &params.repo_id), ("sha", &params.sha)],
    )?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    entry
        .stash_show(&GitService::call(&conn, ctx), &params.sha)
        .await
        .map_err(error::git)
}

async fn preflight_branch(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitPreflightStashBranchArgs,),
) -> Result<StashBranchPreflight, ServiceError> {
    let params = args.params;
    require(
        "preflight.stashBranch",
        &[
            ("repoId", &params.repo_id),
            ("sha", &params.sha),
            ("branch", &params.branch),
        ],
    )?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    entry
        .preflight_stash_branch(&GitService::call(&conn, ctx), &params.sha, &params.branch)
        .await
        .map_err(error::git)
}
