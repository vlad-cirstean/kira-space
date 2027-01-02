//! One commit, one file and the working tree.

use std::sync::Arc;

use kira_service::{Ctx, Registry, ServiceError};
use kira_svc_gitsession::{Conn, RepoEntry};
use kira_wire::bridge::{
    GIT_SERVICE_BLAME_LINE, GIT_SERVICE_COMMIT_DETAIL, GIT_SERVICE_COMMIT_FILE_DIFF,
    GIT_SERVICE_FILE_GO_TO_TARGET, GIT_SERVICE_FILE_READ, GIT_SERVICE_WORKING_DETAIL,
    GitBlameLineArgs, GitCommitDetailArgs, GitCommitFileDiffArgs, GitFileGoToTargetArgs,
    GitFileReadArgs, GitWorkingDetailArgs,
};
use kira_wire::gitrpc::WorkingDetailResult;
use kira_wire::gitsession::{BlobResult, FileDiffResult, GoToTarget};
use kira_wire::porcelain::{BlameLine, CommitDetail, FileDiffBody, FileDiffBodyKind};
use serde::Serialize;

use crate::check::{ref_arg, require};
use crate::error;
use crate::service::GitService;

/// The largest encoded diff or file a result carries.
const MAX_RESULT: usize = 6 << 20;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_COMMIT_DETAIL, commit);
    to.method(GIT_SERVICE_COMMIT_FILE_DIFF, file_diff);
    to.method(GIT_SERVICE_FILE_READ, read);
    to.method(GIT_SERVICE_FILE_GO_TO_TARGET, go_to_target);
    to.method(GIT_SERVICE_BLAME_LINE, blame_line);
    to.method(GIT_SERVICE_WORKING_DETAIL, working);
}

fn too_large(result: &impl Serialize) -> Result<bool, ServiceError> {
    Ok(serde_json::to_vec(result)?.len() > MAX_RESULT)
}

fn all_required(op: &str, named: &str, values: &[&str]) -> Result<(), ServiceError> {
    if values.iter().any(|value| value.is_empty()) {
        return Err(ServiceError::contract(format!(
            "gitrpc: {op}: {named} are required"
        )));
    }
    Ok(())
}

/// The repository of a request for `path` as it was at `rev`.
fn at_revision(
    service: &GitService,
    window: &str,
    op: &str,
    [repo_id, rev, path]: [&str; 3],
) -> Result<(Arc<Conn>, Arc<RepoEntry>), ServiceError> {
    all_required(op, "repoId, rev and path", &[repo_id, rev, path])?;
    ref_arg("rev", rev)?;
    service.held(window, repo_id)
}

async fn commit(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitCommitDetailArgs,),
) -> Result<CommitDetail, ServiceError> {
    let params = args.params;
    all_required(
        "commit.detail",
        "repoId and sha",
        &[&params.repo_id, &params.sha],
    )?;
    ref_arg("sha", &params.sha)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let parent = params.parent_index.unwrap_or(0);
    entry
        .commit_detail(&GitService::call(&conn, ctx), &params.sha, parent)
        .await
        .map_err(error::git)
}

async fn file_diff(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitCommitFileDiffArgs,),
) -> Result<FileDiffResult, ServiceError> {
    let params = args.params;
    all_required(
        "commit.fileDiff",
        "repoId, sha and path",
        &[&params.repo_id, &params.sha, &params.path],
    )?;
    ref_arg("sha", &params.sha)?;
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let original = params.original_path.as_deref().filter(|p| !p.is_empty());
    let (mut result, raw_bytes) = entry
        .file_diff(
            &GitService::call(&conn, ctx),
            &params.sha,
            &params.path,
            original,
            params.parent_index.unwrap_or(0),
        )
        .await
        .map_err(error::git)?;
    if too_large(&result)? {
        result.body = FileDiffBody {
            kind: FileDiffBodyKind::TOO_LARGE,
            bytes: raw_bytes as i64,
            limit_bytes: MAX_RESULT as i64,
            ..FileDiffBody::default()
        };
    }
    Ok(result)
}

async fn read(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitFileReadArgs,),
) -> Result<BlobResult, ServiceError> {
    let params = args.params;
    let (conn, entry) = at_revision(
        &service,
        &args.window_key,
        "file.read",
        [&params.repo_id, &params.rev, &params.path],
    )?;
    let result = entry
        .blob(&GitService::call(&conn, ctx), &params.rev, &params.path)
        .await
        .map_err(error::git)?;
    if too_large(&result)? {
        return Ok(BlobResult {
            kind: "tooLarge".to_owned(),
            bytes: result.content.len() as i64,
            limit_bytes: MAX_RESULT as i64,
            ..BlobResult::default()
        });
    }
    Ok(result)
}

async fn go_to_target(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitFileGoToTargetArgs,),
) -> Result<GoToTarget, ServiceError> {
    let params = args.params;
    let (conn, entry) = at_revision(
        &service,
        &args.window_key,
        "file.goToTarget",
        [&params.repo_id, &params.rev, &params.path],
    )?;
    entry
        .go_to_target(&GitService::call(&conn, ctx), &params.rev, &params.path)
        .await
        .map_err(error::git)
}

async fn blame_line(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitBlameLineArgs,),
) -> Result<BlameLine, ServiceError> {
    let params = args.params;
    let line = u32::try_from(params.line).unwrap_or(0);
    if params.repo_id.is_empty() || params.path.is_empty() || line < 1 {
        return Err(ServiceError::contract(
            "gitrpc: blame.line: repoId, path and a 1-based line are required",
        ));
    }
    let rev = params.rev.as_str();
    if !rev.is_empty() {
        ref_arg("rev", rev)?;
    }
    let (conn, entry) = service.held(&args.window_key, &params.repo_id)?;
    let rev = (!rev.is_empty()).then_some(rev);
    entry
        .blame_line(&GitService::call(&conn, ctx), rev, &params.path, line)
        .await
        .map_err(error::git)
}

async fn working(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitWorkingDetailArgs,),
) -> Result<WorkingDetailResult, ServiceError> {
    require("working.detail", &[("repoId", &args.params.repo_id)])?;
    let (conn, entry) = service.held(&args.window_key, &args.params.repo_id)?;
    let files = entry
        .working_detail(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)?;
    Ok(WorkingDetailResult { files })
}
