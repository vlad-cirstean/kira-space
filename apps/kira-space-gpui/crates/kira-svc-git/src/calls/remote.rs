//! Fetch, pull and push, with their checks.

use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::bridge::{
    GIT_SERVICE_REMOTE_CANCEL, GIT_SERVICE_REMOTE_PULL_PREFLIGHT,
    GIT_SERVICE_REMOTE_PUSH_PREFLIGHT, GIT_SERVICE_REMOTE_RUN, GitRemoteCancelArgs,
    GitRemotePullPreflightArgs, GitRemotePushPreflightArgs, GitRemoteRunArgs,
};
use kira_wire::channels::GIT_REMOTE_PROGRESS;
use kira_wire::gitpreflight::{PullPreflight, PushPreflight};
use kira_wire::gitrpc::{RemoteCancelResult, RemoteRunParams};
use kira_wire::gitsession::{RemoteOpResult, RemoteProgress};

use crate::check::{nfc, ref_arg, require};
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_REMOTE_PULL_PREFLIGHT, pull_preflight);
    to.method(GIT_SERVICE_REMOTE_PUSH_PREFLIGHT, push_preflight);
    to.method(GIT_SERVICE_REMOTE_RUN, run);
    to.method(GIT_SERVICE_REMOTE_CANCEL, cancel);
}

async fn pull_preflight(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRemotePullPreflightArgs,),
) -> Result<PullPreflight, ServiceError> {
    let params = args.params;
    require(
        "remote.pullPreflight",
        &[("repoId", &params.repo_id), ("branch", &params.branch)],
    )?;
    ref_arg("branch", &params.branch)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let settings = service.settings.repo(&ctx, &nfc(&params.repo_id)).await?;
    entry
        .pull_preflight(
            &GitService::call(&conn, ctx),
            &params.branch,
            &settings.kira_space_pull_strategy,
        )
        .await
        .map_err(error::git)
}

async fn push_preflight(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRemotePushPreflightArgs,),
) -> Result<PushPreflight, ServiceError> {
    let params = args.params;
    require(
        "remote.pushPreflight",
        &[
            ("repoId", &params.repo_id),
            ("branch", &params.branch),
            ("remote", &params.remote),
        ],
    )?;
    ref_arg("branch", &params.branch)?;
    ref_arg("remote", &params.remote)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    entry
        .push_preflight(
            &GitService::call(&conn, ctx),
            &params.remote,
            &params.branch,
        )
        .await
        .map_err(error::git)
}

/// Every one of these reaches git as an argument or picks what it does.
fn check_run(params: &RemoteRunParams) -> Result<(), ServiceError> {
    require(
        "remote.run",
        &[
            ("repoId", &params.repo_id),
            ("kind", &params.kind),
            ("remote", &params.remote),
        ],
    )?;
    ref_arg("remote", &params.remote)?;
    if !params.branch.is_empty() {
        ref_arg("branch", &params.branch)?;
    }
    if !matches!(params.strategy.as_str(), "" | "ffOnly" | "merge" | "rebase") {
        return Err(ServiceError::contract(format!(
            "gitrpc: remote.run: invalid strategy {}",
            params.strategy
        )));
    }
    if params.rebase_merges && (params.kind != "pull" || params.strategy != "rebase") {
        return Err(ServiceError::contract(
            "gitrpc: remote.run: rebaseMerges requires kind pull and strategy rebase",
        ));
    }
    Ok(())
}

/// A transfer goes on when its caller leaves; `remote.cancel` ends a fetch.
async fn run(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRemoteRunArgs,),
) -> Result<RemoteOpResult, ServiceError> {
    let params = args.params;
    check_run(&params)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let (events, window) = (ctx.events(), args.window_key);
    let progress: Arc<dyn Fn(RemoteProgress) + Send + Sync> = Arc::new(move |progress| {
        events.emit_to(&window, GIT_REMOTE_PROGRESS, progress);
    });
    let client = conn.remote_client(Some(progress));
    let call = GitService::call(&conn, ctx.detached());
    entry
        .run_remote(&call, params, Some(client))
        .await
        .map_err(error::git)
}

async fn cancel(
    service: Arc<GitService>,
    _: Ctx,
    (args,): (GitRemoteCancelArgs,),
) -> Result<RemoteCancelResult, ServiceError> {
    require("remote.cancel", &[("repoId", &args.params.repo_id)])?;
    let (_, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    Ok(RemoteCancelResult {
        cancelled: entry.cancel_remote(),
    })
}
