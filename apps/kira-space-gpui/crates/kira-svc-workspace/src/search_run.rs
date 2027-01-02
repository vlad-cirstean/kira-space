//! A search that outlives its call: hits go out as events, in batches.

use std::sync::Arc;
use std::time::Duration;

use kira_base::ids;
use kira_file_search::{FileMatches, Query, Stats, search, validate};
use kira_service::{Batch, Ctx, ServiceError, codes};
use kira_wire::bridge::{CodeSearchEvent, CodeSearchEventErr, CodeWorkspaceSearchHandle};
use kira_wire::channels::CODE_SEARCH;
use kira_wire::filesearch;

use crate::sessions::Session;

const INTERVAL: Duration = Duration::from_millis(60);
const MAX_BATCHED_MATCHES: usize = 256;

type End = (Stats, Option<CodeSearchEventErr>);

fn wire_file(file: FileMatches) -> filesearch::FileMatches {
    filesearch::FileMatches {
        path: file.path,
        truncated: file.truncated,
        matches: file
            .matches
            .into_iter()
            .map(|found| filesearch::Match {
                line: found.line as i64,
                column: found.column as i64,
                end_column: found.end_column as i64,
                preview: found.preview,
                preview_match_start: found.preview_match_start as i64,
                preview_match_end: found.preview_match_end as i64,
                truncated_start: found.truncated_start,
                truncated_end: found.truncated_end,
            })
            .collect(),
    }
}

fn wire_stats(stats: Stats) -> filesearch::Stats {
    filesearch::Stats {
        files_scanned: stats.files_scanned as i64,
        files_matched: stats.files_matched as i64,
        files_skipped: stats.files_skipped as i64,
        matches: stats.matches as i64,
        truncated: stats.truncated,
    }
}

/// Searches the worktree of `session` for the window `window`. It runs until it ends, the next
/// search of the session, [`Session::cancel_search`] or the session's close. A cancel is no error,
/// and the last event, `done`, always comes.
///
/// # Errors
///
/// `E_BAD_REQUEST` for a wrong pattern.
pub fn start_search(
    ctx: &Ctx,
    session: Arc<Session>,
    window: &str,
    query: Query,
) -> Result<CodeWorkspaceSearchHandle, ServiceError> {
    validate(&query).map_err(|why| ServiceError::new(codes::BAD_REQUEST, why.to_string()))?;
    let search_id = ids::new_id();
    let events = ctx.events();
    let (window, id) = (window.to_owned(), search_id.clone());
    let mut next = 0;
    let (batch, flushed) = Batch::new(
        INTERVAL,
        MAX_BATCHED_MATCHES,
        |file: &filesearch::FileMatches| file.matches.len(),
        move |files: Vec<filesearch::FileMatches>, end: Option<End>| {
            // The index of the first file, so a gap shows.
            let seq = next;
            next += files.len() as i64;
            let done = end.is_some();
            let (stats, error) = match end {
                Some((stats, error)) => (Some(wire_stats(stats)), error),
                None => (None, None),
            };
            let event = CodeSearchEvent {
                search_id: id.clone(),
                seq,
                files,
                done,
                stats,
                error,
            };
            events.emit_to(&window, CODE_SEARCH, event);
        },
    );
    ctx.spawn("code search events", async {
        flushed.await;
        Ok(())
    });
    let (run, token) = ctx.detached().cancellable();
    session.begin_search(&token);
    let blocking = run.clone();
    run.spawn("code search", async move {
        blocking
            .blocking(move || {
                let ran = session.files().map_err(Into::into).and_then(|files| {
                    search(&files, &query, &token, |file| batch.push(wire_file(file)))
                });
                batch.finish(match ran {
                    Ok(stats) => (stats, None),
                    Err(why) => {
                        let error = CodeSearchEventErr {
                            code: codes::INTERNAL.to_owned(),
                            message: why.to_string(),
                        };
                        (Stats::default(), Some(error))
                    }
                });
            })
            .await
    });
    Ok(CodeWorkspaceSearchHandle { search_id })
}
