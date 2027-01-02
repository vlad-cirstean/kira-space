//! The review of a worktree's uncommitted files, beside the committed record of each.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use kira_base::digest::sha256_hex;
use kira_files::{Kind, Policy, Service as Files};
use kira_service::{Ctx, ServiceError, codes};
use kira_svc_gitclient::Call;
use kira_wire::adewire::{ReviewWorkingFileReview, ReviewWorkingMarkFile, ReviewWorkingMarkResult};
use kira_wire::gitreview::LineRange;
use kira_wire::gitsession::{CommentEntry, ReviewFileStatus};
use kira_wire::porcelain::{FileDiffBody, FileDiffBodyKind};

use crate::anchor::{Memo, anchor_working, wire};
use crate::comments::{Draft, Written};
use crate::content::{Content, content_at};
use crate::delta::{content_delta, normalize_state, record_ranges, unparsed};
use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::export::sort_anchored;
use crate::files::{unreviewed, working_status};
use crate::project::project_ranges;
use crate::ranges::{subtract, union};
use crate::records::{ContentKind, Origin, Put, ReviewState, WorkingRecord};
use crate::removed::Gone;
use crate::snapshot::MAX_SNAPSHOT_BYTES;

/// What a client echoes for a file it has not got.
const ABSENT: &str = "absent";

/// One worktree under review, as of the head it was opened at.
pub struct WorkingReview {
    pub(crate) review: RepoReview,
    pub(crate) branch: String,
    /// Empty before the first commit.
    pub(crate) head: String,
    files: Arc<Files>,
}

/// The review status and the content identity of each file asked about.
#[derive(Debug, Default)]
pub struct WorkingStates {
    pub reviews: BTreeMap<String, ReviewFileStatus>,
    pub content_hashes: BTreeMap<String, String>,
}

fn bad_path(error: impl std::fmt::Display) -> ReviewError {
    ReviewError::Storage(ServiceError::new(
        codes::BAD_REQUEST,
        format!("bad path: {error}"),
    ))
}

fn worktree_files(dir: &Path) -> Result<Files, ReviewError> {
    let policy = Policy {
        root: Some(dir.to_path_buf()),
        existing: true,
        ..Policy::default()
    };
    Files::new(policy).map_err(bad_path)
}

fn wire_hash(content: &Content) -> &str {
    if content.hash.is_empty() {
        ABSENT
    } else {
        &content.hash
    }
}

/// The worktree side of `path`.
fn read_current(files: &Files, path: &str) -> Result<Content, ReviewError> {
    files.path(Path::new(path)).map_err(bad_path)?;
    let found = kira_svc_workspace::read_file(files, path).map_err(bad_path)?;
    Ok(match found.kind.as_str() {
        "found" if found.text.len() > MAX_SNAPSHOT_BYTES => {
            Content::other(ContentKind::TooLarge, found.bytes)
        }
        "found" => Content::text(found.text.into_bytes()),
        "binary" => Content::other(ContentKind::Binary, found.bytes),
        "tooLarge" => Content::other(ContentKind::TooLarge, found.bytes),
        _ => Content::other(ContentKind::Absent, 0),
    })
}

/// A digest of the listed files' size and time, with no git and no content read, so a window sees
/// edits nothing announced.
pub async fn working_stamp(
    ctx: &Ctx,
    dir: PathBuf,
    paths: Vec<String>,
) -> Result<String, ReviewError> {
    let stamp = ctx.blocking(move || {
        let files = worktree_files(&dir)?;
        let mut seen = String::new();
        for path in paths {
            let name = Path::new(&path);
            files.path(name).map_err(bad_path)?;
            // Writing to a `String` does not fail.
            match files.stat(name) {
                Ok(info) => {
                    let modified = info.modified.duration_since(UNIX_EPOCH);
                    let nanos = modified.map_or(0, |since| since.as_nanos());
                    writeln!(seen, "{path}\0{}\0{nanos}\0{}", info.size, info.mode).ok();
                }
                Err(error) if error.kind() == Kind::NotFound => {
                    writeln!(seen, "{path}\0{ABSENT}").ok();
                }
                Err(error) => return Err(bad_path(error)),
            }
        }
        Ok(sha256_hex(seen.as_bytes()))
    });
    stamp.await?
}

/// A record's ranges moved onto `current`, and the patch that moved them.
async fn project_working(
    review: &RepoReview,
    call: &Call,
    record: &WorkingRecord,
    snapshot: &[u8],
    current: &Content,
) -> Result<(Vec<LineRange>, Option<FileDiffBody>), ReviewError> {
    let reviewed = record_ranges(record.state, record.line_count, &record.ranges);
    let text = record.content_kind == ContentKind::Text && current.kind == ContentKind::Text;
    if !text || reviewed.is_empty() {
        return Ok((Vec::new(), None));
    }
    if record.content_hash == current.hash {
        return Ok((project_ranges(&reviewed, &[], current.lines()), None));
    }
    let old = snapshot.to_vec();
    let body = content_delta(&review.entry, call, old, current.text.clone()).await?;
    let moved = project_ranges(&reviewed, &body.hunks, current.lines());
    Ok((moved, Some(body)))
}

/// The patch from the head's side to the worktree's.
async fn working_body(
    review: &RepoReview,
    call: &Call,
    head: Content,
    current: &Content,
) -> Result<FileDiffBody, ReviewError> {
    let textual = |side: &Content| matches!(side.kind, ContentKind::Text | ContentKind::Absent);
    if textual(&head) && textual(current) {
        return content_delta(&review.entry, call, head.text, current.text.clone()).await;
    }
    let too_large = head.kind == ContentKind::TooLarge || current.kind == ContentKind::TooLarge;
    Ok(if too_large {
        FileDiffBody {
            kind: FileDiffBodyKind::TOO_LARGE,
            bytes: head.bytes.max(current.bytes),
            limit_bytes: i64::try_from(kira_svc_gitsession::MAX_PATCH_BYTES).unwrap_or(i64::MAX),
            ..FileDiffBody::default()
        }
    } else {
        FileDiffBody {
            kind: FileDiffBodyKind::BINARY,
            old_bytes: Some(head.bytes),
            new_bytes: Some(current.bytes),
            ..FileDiffBody::default()
        }
    })
}

impl RepoReview {
    /// The review of the worktree at `dir`, kept under `branch`. The caller takes the folder from
    /// what it knows of the branch, never from a client.
    pub async fn working(
        &self,
        call: &Call,
        branch: &str,
        dir: &Path,
    ) -> Result<WorkingReview, ReviewError> {
        let (_, head) = self.entry.worktree_head(call, dir).await?;
        let files = worktree_files(dir)?;
        Ok(WorkingReview {
            review: self.clone(),
            branch: branch.to_owned(),
            head,
            files: Arc::new(files),
        })
    }
}

impl WorkingReview {
    pub fn head(&self) -> &str {
        &self.head
    }

    pub(crate) async fn current(&self, call: &Call, path: &str) -> Result<Content, ReviewError> {
        let (files, path) = (self.files.clone(), path.to_owned());
        let read = call.ctx.blocking(move || read_current(&files, &path));
        read.await?
    }

    async fn at_head(&self, call: &Call, path: &str) -> Result<Content, ReviewError> {
        if self.head.is_empty() {
            return Ok(Content::other(ContentKind::Absent, 0));
        }
        let (content, _) = content_at(&self.review.entry, call, &self.head, path).await?;
        Ok(content)
    }

    /// One uncommitted file's diff with the reviewed ranges moved onto its current content.
    pub async fn file(
        &self,
        call: &Call,
        path: &str,
    ) -> Result<ReviewWorkingFileReview, ReviewError> {
        let current = self.current(call, path).await?;
        let head = self.at_head(call, path).await?;
        let review = &self.review;
        let body = working_body(review, call, head, &current).await?;
        let found = review
            .store()
            .working_record(&call.ctx, review.repo(), &self.branch, path)
            .await?;
        let reviewed_ranges = match found {
            Some((record, snapshot)) => {
                let snapshot = snapshot.unwrap_or_default();
                project_working(review, call, &record, &snapshot, &current)
                    .await?
                    .0
            }
            None => Vec::new(),
        };
        review.touch(call, &self.branch).await?;
        Ok(ReviewWorkingFileReview {
            path: path.to_owned(),
            body,
            reviewed_ranges,
            line_count: current.lines(),
            content_kind: current.kind.as_str().to_owned(),
        })
    }

    /// Marks or unmarks files, whole or by ranges. Every path whose content is not the one the
    /// client was shown is checked before any is written, so a conflict marks nothing.
    pub async fn mark(
        &self,
        call: &Call,
        paths: &[String],
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
        shown: &BTreeMap<String, String>,
    ) -> Result<ReviewWorkingMarkResult, ReviewError> {
        // A commit made since the last look must land before this mark rewrites the head.
        self.promote(call).await?;
        let mut sides = Vec::with_capacity(paths.len());
        for path in paths {
            let current = self.current(call, path).await?;
            if shown
                .get(path)
                .is_some_and(|want| want != wire_hash(&current))
            {
                return Err(ReviewError::WorkingChanged);
            }
            if ranges.is_some() && current.kind != ContentKind::Text {
                return Err(ReviewError::RangedMarkNeedsText);
            }
            sides.push(current);
        }
        let mut files = Vec::with_capacity(paths.len());
        for (path, current) in paths.iter().zip(sides) {
            let (branch, head) = (self.branch.clone(), self.head.clone());
            let (path, ranges) = (path.clone(), ranges.clone());
            let marked = self.review.run_to_end(call, async move |review, call| {
                let _file = review.hub.files.lock(review.key(&branch, &path)).await;
                let review_of = mark_working(
                    &review,
                    &call,
                    (&branch, &head, &path),
                    current,
                    reviewed,
                    ranges,
                )
                .await?;
                Ok(ReviewWorkingMarkFile {
                    path,
                    review: review_of,
                })
            });
            files.push(marked.await?);
        }
        Ok(ReviewWorkingMarkResult { files })
    }

    /// The status and content identity of each path.
    pub async fn states(
        &self,
        call: &Call,
        paths: &[String],
    ) -> Result<WorkingStates, ReviewError> {
        let records = self
            .review
            .store()
            .working_records(&call.ctx, self.review.repo(), &self.branch)
            .await?;
        let mut out = WorkingStates::default();
        for path in paths {
            let current = self.current(call, path).await?;
            let status = records.get(path).map_or_else(unreviewed, |record| {
                working_status(record, record.content_hash != current.hash)
            });
            out.reviews.insert(path.clone(), status);
            out.content_hashes
                .insert(path.clone(), wire_hash(&current).to_owned());
        }
        Ok(out)
    }

    /// The working comments anchored to what the worktree holds now.
    pub async fn comments(&self, call: &Call) -> Result<Vec<CommentEntry>, ReviewError> {
        self.promote(call).await?;
        let review = &self.review;
        let stored = review
            .store()
            .comments(&call.ctx, review.repo(), &self.branch)
            .await?;
        let mut sides: BTreeMap<String, Content> = BTreeMap::new();
        let mut memo = Memo::default();
        let mut out = Vec::new();
        for comment in stored {
            if comment.origin != Origin::Working {
                continue;
            }
            if !sides.contains_key(&comment.path) {
                let side = self.current(call, &comment.path).await?;
                sides.insert(comment.path.clone(), side);
            }
            let Some(current) = sides.get(&comment.path) else {
                continue;
            };
            let place = anchor_working(&review.entry, call, &comment, current, &mut memo).await?;
            out.push(wire(comment, place));
        }
        sort_anchored(&mut out);
        review.touch(call, &self.branch).await?;
        Ok(out)
    }

    /// A comment on uncommitted text; `shown` is the content identity the client wrote it on,
    /// empty to skip the check.
    pub async fn add_comment(
        &self,
        call: &Call,
        draft: Draft<'_>,
        shown: &str,
    ) -> Result<CommentEntry, ReviewError> {
        self.promote(call).await?;
        let current = self.current(call, draft.path).await?;
        if !shown.is_empty() && shown != wire_hash(&current) {
            return Err(ReviewError::WorkingChanged);
        }
        let written = Written {
            origin: Origin::Working,
            sha: self.head.clone(),
            identity: current.hash.clone(),
        };
        self.review
            .store_comment(call, &self.branch, draft, current, written)
            .await
    }

    /// Captures reviewed uncommitted lines that left the worktree.
    pub async fn capture_removed(&self, call: &Call) -> Result<(), ReviewError> {
        self.review
            .capture_working(call, &self.branch, async |path| {
                self.current(call, path).await
            })
            .await
    }
}

/// One uncommitted mark, in `current`'s numbers. The caller holds the file's lock.
async fn mark_working(
    review: &RepoReview,
    call: &Call,
    (branch, head, path): (&str, &str, &str),
    current: Content,
    reviewed: bool,
    ranges: Option<Vec<LineRange>>,
) -> Result<ReviewFileStatus, ReviewError> {
    let found = review
        .store()
        .working_record(&call.ctx, review.repo(), branch, path)
        .await?;
    let lines = current.lines();
    let mut existing = Vec::new();
    if let Some((record, snapshot)) = found {
        let snapshot = snapshot.unwrap_or_default();
        let (moved, body) = project_working(review, call, &record, &snapshot, &current).await?;
        existing = moved;
        let absent = match record.content_kind {
            ContentKind::Text => current.kind != ContentKind::Text,
            _ => current.kind == ContentKind::Absent,
        };
        let gone = Gone {
            hunks: body.as_ref().map_or(&[], |body| &body.hunks),
            absent,
            unreadable: body.as_ref().is_some_and(unparsed),
        };
        review
            .keep_removed(call, branch, &record, snapshot, gone)
            .await;
    }
    let (state, ranges) = match ranges {
        None if reviewed => (ReviewState::Full, Vec::new()),
        None => (ReviewState::Partial, Vec::new()),
        Some(given) => {
            let given = project_ranges(&given, &[], lines);
            let next = if reviewed {
                union(&existing, &given)
            } else {
                subtract(&existing, &given)
            };
            normalize_state(next, lines)
        }
    };
    let record = WorkingRecord {
        path: path.to_owned(),
        state,
        head_sha: head.to_owned(),
        reviewed_at: review.store().now(),
        content_hash: current.hash,
        content_kind: current.kind,
        content_bytes: current.bytes,
        line_count: lines,
        ranges,
        removal_checked: String::new(),
    };
    let status = working_status(&record, false);
    let put = Put {
        record,
        content: current.text,
    };
    review
        .store()
        .put_working(&call.ctx, review.repo(), branch, put)
        .await?;
    Ok(status)
}
