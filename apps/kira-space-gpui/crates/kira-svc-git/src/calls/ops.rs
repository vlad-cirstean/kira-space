use std::sync::Arc;

use kira_messages::text::backend::SpaceGitrpcUnknownMethodBody;
use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::bridge::{GIT_SERVICE_OP_RUN, GitOpRunArgs};
use kira_wire::codes;
use kira_wire::gitsession::OpResult;

use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_OP_RUN, run);
}

/// A write goes on when its caller leaves or its window closes: git must not be killed halfway.
async fn run(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitOpRunArgs,),
) -> Result<OpResult, ServiceError> {
    let params = args.params;
    if params.repo_id.is_empty() || params.op.kind.is_empty() {
        return Err(ServiceError::contract(
            "gitrpc: op.run: repoId and op.kind are required",
        ));
    }
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let kind = params.op.kind.clone();
    let call = GitService::call(&conn, ctx.detached());
    entry
        .run_op(&call, params.op)
        .await
        .map_err(|failed| match failed.code() {
            codes::UNKNOWN_METHOD => {
                let method = format!("op.run {kind}");
                ServiceError::text(
                    codes::UNKNOWN_METHOD,
                    SpaceGitrpcUnknownMethodBody { method: &method },
                )
            }
            codes::BAD_REQUEST => ServiceError::new(
                codes::BAD_REQUEST,
                format!("gitrpc: op.run: {}", failed.message()),
            ),
            _ => error::git(failed),
        })
}
