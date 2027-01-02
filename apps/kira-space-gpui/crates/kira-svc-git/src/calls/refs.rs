use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::bridge::{
    GIT_SERVICE_PREFLIGHT_CHECKOUT, GIT_SERVICE_REFS_LIST, GIT_SERVICE_STATUS_GET,
    GitPreflightCheckoutArgs, GitRefsListArgs, GitStatusGetArgs,
};
use kira_wire::gitpreflight::{CheckoutPreflight, StatusSummary};
use kira_wire::gitsession::RefsResult;

use crate::check::{ref_arg, require};
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_REFS_LIST, list);
    to.method(GIT_SERVICE_STATUS_GET, status);
    to.method(GIT_SERVICE_PREFLIGHT_CHECKOUT, preflight_checkout);
}

async fn list(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRefsListArgs,),
) -> Result<RefsResult, ServiceError> {
    require("refs.list", &[("repoId", &args.params.repo_id)])?;
    let (conn, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    entry
        .refs(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)
}

async fn status(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitStatusGetArgs,),
) -> Result<StatusSummary, ServiceError> {
    require("status.get", &[("repoId", &args.params.repo_id)])?;
    let (conn, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    entry
        .status(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)
}

async fn preflight_checkout(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitPreflightCheckoutArgs,),
) -> Result<CheckoutPreflight, ServiceError> {
    let params = args.params;
    if params.repo_id.is_empty()
        || params.target.is_empty()
        || !matches!(params.mode.as_str(), "switch" | "detach")
    {
        return Err(ServiceError::contract(
            "gitrpc: preflight.checkout: repoId, target and a valid mode are required",
        ));
    }
    ref_arg("target", &params.target)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    entry
        .preflight_checkout(&GitService::call(&conn, ctx), &params.target, &params.mode)
        .await
        .map_err(error::git)
}
