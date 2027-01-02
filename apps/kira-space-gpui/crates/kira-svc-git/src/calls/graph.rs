//! The graph's walk: its status and pages as calls, its chunks over the graph stream.

use std::sync::Arc;

use kira_git_porcelain::log::{RangeSpec, Scope, WalkSpec};
use kira_git_porcelain::store::encode_chunk_frame;
use kira_service::{BoxFuture, Ctx, Registry, ServiceError};
use kira_svc_gitsession::{Conn, Walk};
use kira_wire::bridge::{
    GIT_SERVICE_GRAPH_LOAD_MORE, GIT_SERVICE_GRAPH_REFRESH, GIT_SERVICE_GRAPH_REPORT_FAILURE,
    GIT_SERVICE_GRAPH_STATUS, GitGraphLoadMoreArgs, GitGraphRefreshArgs, GitGraphReportFailureArgs,
    GitGraphStatusArgs,
};
use kira_wire::codes;
use kira_wire::gitrpc::{
    CommitRangeParams, GraphChunk, GraphLoadMoreResult, GraphRefreshResult, GraphStatusResult,
    GraphStreamParams,
};
use kira_wire::{Empty, Json};
use serde_json::json;
use tokio::sync::mpsc;

use crate::check::{nfc, ref_arg, require};
use crate::error;
use crate::plane::{Chunks, GraphSource, known_fields};
use crate::service::GitService;

pub(super) fn register(to: &mut Registry) {
    to.method(GIT_SERVICE_GRAPH_STATUS, status);
    to.method(GIT_SERVICE_GRAPH_LOAD_MORE, load_more);
    to.method(GIT_SERVICE_GRAPH_REFRESH, refresh);
    to.method(GIT_SERVICE_GRAPH_REPORT_FAILURE, report_failure);
}

fn ranged(range: &CommitRangeParams) -> Result<WalkSpec, ServiceError> {
    ref_arg("range.base", &range.base)?;
    ref_arg("range.branch", &range.branch)?;
    Ok(WalkSpec {
        range: Some(RangeSpec {
            base: range.base.clone(),
            branch: range.branch.clone(),
        }),
        ..WalkSpec::default()
    })
}

/// The window's walk of `range`, or of the graph as the repository's settings have it.
pub(super) async fn walk_of(
    service: &GitService,
    ctx: &Ctx,
    conn: &Conn,
    repo_id: &str,
    range: Option<&CommitRangeParams>,
) -> Result<Arc<Walk>, ServiceError> {
    // Refused before the settings are read: an unheld repository has none to read.
    conn.entry(repo_id).map_err(error::git)?;
    let settings = service.settings.repo(ctx, repo_id).await?;
    let spec = match range {
        Some(range) => ranged(range)?,
        None => WalkSpec {
            scope: match settings.kira_space_graph_scope.as_str() {
                "head" => Scope::Head,
                _ => Scope::All,
            },
            exclude_stash: !settings.kira_space_stash_show_in_graph,
            ..WalkSpec::default()
        },
    };
    let page_size = usize::try_from(settings.kira_space_graph_page_size).unwrap_or(0);
    conn.walk(repo_id, spec, page_size, None)
        .await
        .map_err(error::git)
}

async fn status(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitGraphStatusArgs,),
) -> Result<GraphStatusResult, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    let params = args.params;
    require("graph.status", &[("repoId", &params.repo_id)])?;
    let repo_id = nfc(&params.repo_id);
    let walk = match &params.range {
        Some(range) => {
            ranged(range)?;
            conn.review_walk(&repo_id)
        }
        None => conn.graph_walk(&repo_id),
    };
    let Some(walk) = walk else {
        return Ok(GraphStatusResult::default());
    };
    walk.status(&GitService::call(&conn, ctx))
        .await
        .map_err(error::git)
}

async fn load_more(
    service: Arc<GitService>,
    ctx: Ctx,
    (args,): (GitGraphLoadMoreArgs,),
) -> Result<GraphLoadMoreResult, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    let params = args.params;
    require("graph.loadMore", &[("repoId", &params.repo_id)])?;
    service.git(&ctx).await?;
    let repo_id = nfc(&params.repo_id);
    let walk = walk_of(&service, &ctx, &conn, &repo_id, params.range.as_ref()).await?;
    let pages = params.pages.filter(|&pages| pages > 0).unwrap_or(1);
    let started = walk
        .load_more(&GitService::call(&conn, ctx), pages)
        .await
        .map_err(error::git)?;
    Ok(GraphLoadMoreResult { started })
}

async fn refresh(
    service: Arc<GitService>,
    _: Ctx,
    (args,): (GitGraphRefreshArgs,),
) -> Result<GraphRefreshResult, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    require("graph.refresh", &[("repoId", &args.params.repo_id)])?;
    let walk = conn.graph_walk(&nfc(&args.params.repo_id));
    if let Some(walk) = &walk {
        walk.mark_stale();
    }
    Ok(GraphRefreshResult {
        restarted: walk.is_some(),
    })
}

/// A failure the app saw. The words are composed here, never taken from the app.
async fn report_failure(
    service: Arc<GitService>,
    _: Ctx,
    (args,): (GitGraphReportFailureArgs,),
) -> Result<Empty, ServiceError> {
    let conn = service.windows().of(&args.window_key)?;
    require("graph.reportFailure", &[("repoId", &args.params.repo_id)])?;
    if args.params.reason != "corrupted" {
        return Err(ServiceError::contract(
            "gitrpc: graph.reportFailure: unknown reason",
        ));
    }
    conn.record_failure(
        &nfc(&args.params.repo_id),
        "graph.load",
        "graph data stream was corrupted; the graph was reset",
    );
    Ok(Empty::default())
}

/// What an `open` frame of the graph stream asks for.
pub(crate) struct Source(pub(crate) Arc<GitService>);

impl GraphSource for Source {
    fn open(
        &self,
        ctx: Ctx,
        window: String,
        params: Json,
        chunks: Chunks,
    ) -> BoxFuture<'static, Result<(), ServiceError>> {
        let service = self.0.clone();
        Box::pin(async move { stream(service, ctx, window, params, chunks).await })
    }
}

fn stream_params(params: Json) -> Result<GraphStreamParams, ServiceError> {
    let refused = |why| ServiceError::new(codes::BAD_REQUEST, format!("graph.stream: {why}"));
    known_fields(&params, &["repoId", "resumeThroughRow", "range"]).map_err(refused)?;
    if let Some(range) = params.get("range").filter(|range| !range.is_null()) {
        known_fields(range, &["base", "branch"]).map_err(refused)?;
    }
    serde_json::from_value(params).map_err(|error| refused(error.to_string()))
}

async fn stream(
    service: Arc<GitService>,
    ctx: Ctx,
    window: String,
    params: Json,
    chunks: Chunks,
) -> Result<(), ServiceError> {
    let params = stream_params(params)?;
    let conn = service
        .windows()
        .lookup(&window)
        .ok_or_else(error::repo_not_open)?;
    require("graph.stream", &[("repoId", &params.repo_id)])?;
    // Echoed in each chunk as the events spell it.
    let repo_id = nfc(&params.repo_id);
    service.git(&ctx).await?;
    let sent = async {
        let walk = walk_of(&service, &ctx, &conn, &repo_id, params.range.as_ref()).await?;
        send_chunks(&conn, &walk, ctx.clone(), &repo_id, &params, &chunks).await
    };
    let sent = sent.await;
    if let Err(failed) = &sent
        && !ctx.is_cancelled()
        && failed.code != codes::CONFLICT
    {
        conn.record_failure(
            &repo_id,
            "graph.load",
            &format!("graph load failed: {}", failed.message),
        );
    }
    sent
}

async fn send_chunks(
    conn: &Conn,
    walk: &Walk,
    ctx: Ctx,
    repo_id: &str,
    params: &GraphStreamParams,
    chunks: &Chunks,
) -> Result<(), ServiceError> {
    let call = GitService::call(conn, ctx);
    // One chunk of room: a stream out of credit stops the walk's reading.
    let (read, mut taken) = mpsc::channel(1);
    let walking = async move { walk.stream(&call, params.resume_through_row, &read).await };
    let sending = async move {
        while let Some(chunk) = taken.recv().await {
            let header = GraphChunk {
                repo_id: repo_id.to_owned(),
                seq: chunk.seq as i64,
                from: chunk.from as i64,
                to: chunk.to as i64,
                source: chunk.source.to_owned(),
                remaining: chunk.remaining as i64,
                exhausted: chunk.exhausted,
                commits: json!({"$fb": "gitwire/1", "d": {"$blob": true}}),
            };
            let blob = encode_chunk_frame(&chunk.packed);
            chunks.send(serde_json::to_value(header)?, &blob).await?;
        }
        Ok(())
    };
    let both = async {
        let (walked, sent): (_, Result<(), ServiceError>) = tokio::join!(walking, sending);
        // Why a chunk was not sent says more than the walk it stopped.
        sent?;
        walked.map_err(error::git)
    };
    // A closed repository ends a stream that waits for credit the app may never grant.
    tokio::select! {
        biased;
        done = both => done,
        () = walk.disposed() => Err(error::repo_not_open()),
    }
}
