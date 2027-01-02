use std::path::Path;
use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_wire::Empty;
use kira_wire::bridge::{
    GIT_SERVICE_APP_INIT, GIT_SERVICE_REPO_CLOSE, GIT_SERVICE_REPO_OPEN, GIT_SERVICE_RESET_WINDOW,
    GitAppInitArgs, GitRepoCloseArgs, GitRepoOpenArgs, GitResetWindowArgs,
};
use kira_wire::codes;
use kira_wire::gitrpc::{AppInitResult, RepoOpenResult};

use crate::check::{nfc, require};
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_APP_INIT, app_init);
    to.method(GIT_SERVICE_REPO_OPEN, open);
    to.method(GIT_SERVICE_REPO_CLOSE, close);
    to.method(GIT_SERVICE_RESET_WINDOW, reset);
}

async fn app_init(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitAppInitArgs,),
) -> Result<AppInitResult, ServiceError> {
    service.windows().of(&args.window_key)?;
    Ok(AppInitResult {
        server_version: service.version.clone(),
        git: service.git_status(&ctx).await,
        date_format: service.settings.date_format(),
    })
}

async fn open(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitRepoOpenArgs,),
) -> Result<RepoOpenResult, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    require("repo.open", &[("path", &args.params.path)])?;
    let path = nfc(&args.params.path);
    let status = service.git_status(&ctx).await;
    if status.kind != "ok" {
        return Ok(RepoOpenResult {
            kind: "gitUnavailable".to_owned(),
            git: Some(status),
            ..RepoOpenResult::default()
        });
    }
    let call = GitService::call(&conn, ctx);
    let opened = conn
        .open(
            &service.registry,
            &call,
            Path::new(&status.path),
            Path::new(&path),
        )
        .await;
    let mut summary = match opened {
        Ok(summary) => summary,
        Err(failed) if failed.code() == codes::GIT_NOT_A_REPOSITORY => {
            return Ok(RepoOpenResult {
                kind: "notARepository".to_owned(),
                path,
                ..RepoOpenResult::default()
            });
        }
        Err(failed) => return Err(error::git(failed)),
    };
    // The head as it is now, not as it was when the repository was first opened.
    if let Ok(entry) = conn.entry(&summary.repo_id)
        && let Ok(head) = entry.head(&call).await
    {
        summary.head = head;
    }
    Ok(RepoOpenResult {
        kind: "ok".to_owned(),
        repo: Some(summary),
        ..RepoOpenResult::default()
    })
}

/// Always answers: closing what is not held changes nothing.
async fn close(
    service: Arc<GitService>,
    _: Ctx,
    (args,): (GitRepoCloseArgs,),
) -> Result<Empty, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    require("repo.close", &[("repoId", &args.params.repo_id)])?;
    conn.close_repo(&nfc(&args.params.repo_id)).await;
    Ok(Empty::default())
}

async fn reset(
    service: Arc<GitService>,
    _: Ctx,
    (args,): (GitResetWindowArgs,),
) -> Result<Empty, ServiceError> {
    service.windows().reset(&args.window_key).await;
    Ok(Empty::default())
}
