//! Where a comment's lines are now: exact, projected, removed, stale or uncommitted.

use std::collections::HashMap;

use kira_svc_gitclient::Call;
use kira_svc_gitsession::RepoEntry;
use kira_wire::gitreview::{CommentAnchor, LineRange};
use kira_wire::gitsession::{CommentEntry, CommentReply};
use kira_wire::porcelain::DiffHunk;

use crate::content::{Content, blob_oid, content_at};
use crate::delta::content_delta;
use crate::error::ReviewError;
use crate::project::project_ranges;
use crate::records::{Comment, ContentKind, Origin};

/// What one listing has already asked git.
#[derive(Default)]
pub(crate) struct Memo {
    lines: HashMap<String, i64>,
    /// By path and the content the comment was written on.
    hunks: HashMap<(String, String), Vec<DiffHunk>>,
}

pub(crate) type Place = (CommentAnchor, LineRange);

/// A split projection as the one range a comment carries.
pub(crate) fn envelope(ranges: &[LineRange]) -> Option<LineRange> {
    let start = ranges.iter().map(|one| one.start).min()?;
    let end = ranges.iter().map(|one| one.end).max()?;
    Some(LineRange { start, end })
}

fn projected(comment: &Comment, hunks: &[DiffHunk], lines: i64) -> Place {
    match envelope(&project_ranges(
        std::slice::from_ref(&comment.range),
        hunks,
        lines,
    )) {
        Some(range) => (CommentAnchor::PROJECTED, range),
        None => (CommentAnchor::REMOVED, comment.range.clone()),
    }
}

/// A committed comment as of commit `at`.
pub(crate) async fn anchor_at(
    entry: &RepoEntry,
    call: &Call,
    at: &str,
    comment: &Comment,
    memo: &mut Memo,
) -> Result<Place, ReviewError> {
    // Its lines are the worktree's: a commit diff would misplace them.
    if comment.origin == Origin::Working {
        return Ok((CommentAnchor::UNCOMMITTED, comment.range.clone()));
    }
    let path = comment.path.as_str();
    if blob_oid(entry, call, at, path).await? == comment.anchor_blob_oid {
        return Ok((CommentAnchor::EXACT, comment.range.clone()));
    }
    if !entry.is_ancestor(call, &comment.anchor_sha, at).await? {
        return Ok((CommentAnchor::STALE, comment.range.clone()));
    }
    let key = (comment.path.clone(), comment.anchor_sha.clone());
    if !memo.hunks.contains_key(&key) {
        let from = Some(comment.anchor_sha.as_str());
        let patch = entry.patch(call, from, at, path.as_bytes(), None).await?;
        memo.hunks.insert(key.clone(), patch.body.hunks);
    }
    let lines = match memo.lines.get(path) {
        Some(&lines) => lines,
        None => {
            let lines = content_at(entry, call, at, path).await?.0.lines();
            memo.lines.insert(comment.path.clone(), lines);
            lines
        }
    };
    let hunks = memo.hunks.get(&key).map_or(&[][..], Vec::as_slice);
    Ok(projected(comment, hunks, lines))
}

/// A working comment against what its file holds now.
pub(crate) async fn anchor_working(
    entry: &RepoEntry,
    call: &Call,
    comment: &Comment,
    current: &Content,
    memo: &mut Memo,
) -> Result<Place, ReviewError> {
    let text = current.kind == ContentKind::Text;
    if text && comment.anchor_blob_oid == current.hash {
        return Ok((CommentAnchor::EXACT, comment.range.clone()));
    }
    if !text || comment.anchor_content.is_empty() {
        return Ok((CommentAnchor::REMOVED, comment.range.clone()));
    }
    let key = (comment.path.clone(), comment.anchor_blob_oid.clone());
    if !memo.hunks.contains_key(&key) {
        let old = comment.anchor_content.clone();
        let body = content_delta(entry, call, old, current.text.clone()).await?;
        memo.hunks.insert(key.clone(), body.hunks);
    }
    let hunks = memo.hunks.get(&key).map_or(&[][..], Vec::as_slice);
    Ok(projected(comment, hunks, current.lines()))
}

pub(crate) fn wire(comment: Comment, (anchor, range): Place) -> CommentEntry {
    CommentEntry {
        id: comment.id,
        path: comment.path,
        range,
        body: comment.body,
        anchor,
        anchor_sha: comment.anchor_sha,
        created_at: comment.created_at,
        kind: comment.kind.as_str().to_owned(),
        state: comment.state.as_str().to_owned(),
        replies: comment
            .replies
            .into_iter()
            .map(|reply| CommentReply {
                id: reply.id,
                author: reply.author.as_str().to_owned(),
                body: reply.body,
                at: reply.at,
            })
            .collect(),
        sent_at: comment.sent_at,
        origin: comment.origin.as_str().to_owned(),
    }
}
