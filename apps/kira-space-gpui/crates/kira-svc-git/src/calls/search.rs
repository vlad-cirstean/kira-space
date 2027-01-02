use std::sync::Arc;

use kira_file_search::{CommitQuery, CompiledQuery, compile_commit_query};
use kira_service::{Ctx, Registry, ServiceError};
use kira_svc_gitsession::Limits;
use kira_wire::bridge::{GIT_SERVICE_SEARCH_RUN, GitSearchRunArgs};
use kira_wire::gitrpc::SearchRunResult;

use super::graph::walk_of;
use crate::check::{nfc, require};
use crate::error;
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_SEARCH_RUN, run);
}

async fn run(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitSearchRunArgs,),
) -> Result<SearchRunResult, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    let params = args.params;
    require("search.run", &[("repoId", &params.repo_id)])?;
    let query = compile_commit_query(CommitQuery {
        text: &params.query.text,
        case_sensitive: params.query.case_sensitive,
        whole_word: params.query.whole_word,
        regex: params.query.regex,
    });
    let query = match query {
        // No walk and no git for an empty query.
        CompiledQuery::Empty => {
            return Ok(SearchRunResult {
                kind: "ok".to_owned(),
                complete: true,
                ..SearchRunResult::default()
            });
        }
        CompiledQuery::Invalid(why) => {
            return Ok(SearchRunResult {
                kind: "invalidPattern".to_owned(),
                message: format!("gitsearch: invalid pattern: {why}"),
                ..SearchRunResult::default()
            });
        }
        CompiledQuery::Ok(query) => query,
    };
    service.git(&ctx).await?;
    let walk = walk_of(&service, &ctx, &conn, &nfc(&params.repo_id), None).await?;
    let found = walk
        .search(
            &GitService::call(&conn, ctx),
            &query,
            Limits::of(params.limit),
        )
        .await
        .map_err(error::git)?;
    Ok(SearchRunResult {
        kind: "ok".to_owned(),
        hits: found.hits,
        total: found.total as i64,
        truncated: found.truncated,
        scanned: found.scanned as i64,
        complete: found.complete,
        message: String::new(),
    })
}
