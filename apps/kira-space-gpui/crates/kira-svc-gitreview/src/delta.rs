//! What changed between the content a record was taken on and a commit.

use std::path::Path;

use kira_files::Service as Files;
use kira_git_porcelain::review::no_index_diff_args;
use kira_service::{ServiceError, codes};
use kira_svc_gitclient::Call;
use kira_svc_gitclient::catfile::CatError;
use kira_svc_gitsession::{RepoEntry, cat_error};
use kira_wire::gitreview::LineRange;
use kira_wire::porcelain::{DiffHunk, FileDiffBody, FileDiffBodyKind};

use crate::content::{Blob, blob_oid, content_at, count_lines, read_blob};
use crate::error::ReviewError;
use crate::ranges::{count_lines as lines_in, expand};
use crate::records::{ContentKind, FileRecord, ReviewState};

/// One comparison: which tier answered, and what the file holds now.
pub(crate) struct Delta {
    pub(crate) source: &'static str,
    pub(crate) body: FileDiffBody,
    /// Empty when the file is gone.
    pub(crate) current_oid: String,
    pub(crate) line_count: i64,
}

fn identical() -> FileDiffBody {
    FileDiffBody {
        kind: FileDiffBodyKind::EMPTY,
        reason: "identical".to_owned(),
        ..FileDiffBody::default()
    }
}

/// A patch that says nothing about single lines.
pub(crate) fn unparsed(body: &FileDiffBody) -> bool {
    body.kind == FileDiffBodyKind::TOO_LARGE
        || body.kind == FileDiffBodyKind::BINARY
        || body.kind == FileDiffBodyKind::LFS_POINTER
}

/// A record's ranges in its own numbers; a full one covers every line.
pub(crate) fn record_ranges(
    state: ReviewState,
    line_count: i64,
    ranges: &[LineRange],
) -> Vec<LineRange> {
    match state {
        ReviewState::Full => expand(line_count),
        ReviewState::Partial => ranges.to_vec(),
    }
}

/// Full when the ranges cover every line.
pub(crate) fn normalize_state(
    next: Vec<LineRange>,
    line_count: i64,
) -> (ReviewState, Vec<LineRange>) {
    if line_count > 0 && lines_in(&next) == line_count {
        (ReviewState::Full, Vec::new())
    } else {
        (ReviewState::Partial, next)
    }
}

/// The lines added by `hunks`, in new numbers.
pub(crate) fn added_lines(hunks: &[DiffHunk]) -> Vec<LineRange> {
    let added: Vec<LineRange> = hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.kind == kira_wire::porcelain::DiffLineKind::ADD)
        .filter_map(|line| line.new_line)
        .map(|at| crate::ranges::range(at, at))
        .collect();
    crate::ranges::normalize(&added)
}

fn no_temp(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::new(
        codes::INTERNAL,
        format!("gitreview: temporary file: {error}"),
    )
}

/// Git's diff of two contents, so its hunks are the ones every other view has.
pub(crate) async fn content_delta(
    entry: &RepoEntry,
    call: &Call,
    old: Vec<u8>,
    new: Vec<u8>,
) -> Result<FileDiffBody, ReviewError> {
    let written = call.ctx.blocking(move || {
        let files = Files::host();
        let dir = files.temp_dir(None, "kira-review-").map_err(no_temp)?;
        let write = |name: &str, data: &[u8]| {
            let folder: &Path = dir.path();
            files.temp_file(Some(folder), name, data).map_err(no_temp)
        };
        let old = write("old-*", &old)?;
        let new = write("new-*", &new)?;
        Ok::<_, ServiceError>((old, new, dir))
    });
    // The files go before their folder, in this order, when this returns.
    let (old, new, _dir) = written.await??;
    let args = no_index_diff_args(old.path(), new.path());
    // It exits 1 when the two differ.
    let raw = entry.read_exits(call, args, &[0, 1]).await?;
    Ok(entry.patch_of(call, &raw).await?.body)
}

/// The text at `tip:path`, empty for a file that is gone.
async fn current_text(
    entry: &RepoEntry,
    call: &Call,
    tip: &str,
    path: &str,
) -> Result<Vec<u8>, ReviewError> {
    match read_blob(entry, call, tip, path).await? {
        Blob::Found { data, .. } => Ok(data),
        Blob::Missing => Ok(Vec::new()),
        Blob::TooLarge { info } => Err(cat_error(CatError::TooLarge(info)).into()),
    }
}

/// The line count a mark of `tip:path` would store.
async fn current_lines(
    entry: &RepoEntry,
    call: &Call,
    tip: &str,
    path: &str,
) -> Result<i64, ReviewError> {
    let (content, _) = content_at(entry, call, tip, path).await?;
    Ok(content.lines())
}

/// Tiers: the same blob; the commit of the mark is still below the branch; else the stored text
/// against the new one, which a non-text record has not got.
pub(crate) async fn file_delta(
    entry: &RepoEntry,
    call: &Call,
    branch: &str,
    record: &FileRecord,
    snapshot: &[u8],
    tip: &str,
) -> Result<Delta, ReviewError> {
    let path = record.path.as_str();
    let current_oid = blob_oid(entry, call, tip, path).await?;
    let delta = |source, body, line_count| {
        Ok(Delta {
            source,
            body,
            current_oid: current_oid.clone(),
            line_count,
        })
    };
    if current_oid == record.blob_oid {
        return delta("unchanged", identical(), record.line_count);
    }
    let text = record.content_kind == ContentKind::Text;
    if entry
        .is_ancestor(call, &record.reviewed_at_sha, branch)
        .await?
    {
        let from = Some(record.reviewed_at_sha.as_str());
        let patch = entry
            .patch(call, from, tip, path.as_bytes(), None)
            .await?
            .body;
        let lines = if !text {
            // Such a record stores no lines, so hunk arithmetic means nothing.
            current_lines(entry, call, tip, path).await?
        } else if patch.kind == FileDiffBodyKind::TOO_LARGE {
            count_lines(&current_text(entry, call, tip, path).await?)
        } else {
            let grown: i64 = patch
                .hunks
                .iter()
                .map(|hunk| hunk.new_lines - hunk.old_lines)
                .sum();
            record.line_count + grown
        };
        return delta("fast", patch, lines);
    }
    // The commit was rewritten away, or pruned.
    if !text {
        let lines = current_lines(entry, call, tip, path).await?;
        return delta("snapshotUnavailable", identical(), lines);
    }
    let current = current_text(entry, call, tip, path).await?;
    let lines = count_lines(&current);
    let body = content_delta(entry, call, snapshot.to_vec(), current).await?;
    delta("slow", body, lines)
}
