//! Reviewed lines that left a file: captured before their record moves on, listed until dismissed.

use std::collections::BTreeMap;

use kira_svc_gitclient::Call;
use kira_wire::gitsession::{ReviewRemovedEntry, ReviewRemovedResult};
use kira_wire::porcelain::DiffHunk;

use crate::content::{Blob, Content, looks_binary, read_blob};
use crate::delta::{Delta, content_delta, file_delta, record_ranges, unparsed};
use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::files::rename_source;
use crate::project::deleted_ranges;
use crate::records::{
    ContentKind, FileRecord, Origin, RemovedBlock, RemovedSource, ReviewState, WorkingRecord,
};
use crate::snapshot::MAX_SNAPSHOT_BYTES;

/// One block's text on the wire; the store keeps all of it.
const MAX_TEXT_BYTES: usize = 64 << 10;

/// `removal_checked` for a side that does not exist, apart from empty for never checked.
const ABSENT: &str = "absent";

/// What a comparison says became of the reviewed lines.
pub(crate) struct Gone<'a> {
    pub(crate) hunks: &'a [DiffHunk],
    /// The current side is no file.
    pub(crate) absent: bool,
    /// No single line can be told from another, so all are gone.
    pub(crate) unreadable: bool,
}

impl<'a> Gone<'a> {
    pub(crate) fn committed(delta: &'a Delta) -> Self {
        Self {
            hunks: &delta.body.hunks,
            absent: delta.current_oid.is_empty(),
            unreadable: unparsed(&delta.body),
        }
    }
}

/// A record of either kind, as far as its removed lines go.
pub(crate) trait Reviewed {
    fn source(&self) -> RemovedSource;
    fn state(&self) -> ReviewState;
    /// The reviewed lines of a text record, in its own numbers.
    fn lines(&self) -> Vec<kira_wire::gitreview::LineRange>;
}

impl Reviewed for FileRecord {
    fn source(&self) -> RemovedSource {
        RemovedSource {
            origin: Origin::Commit,
            path: self.path.clone(),
            reviewed_at: self.reviewed_at,
            reviewed_at_sha: self.reviewed_at_sha.clone(),
            snapshot_key: self.blob_oid.clone(),
            content_kind: self.content_kind,
        }
    }

    fn state(&self) -> ReviewState {
        self.state
    }

    fn lines(&self) -> Vec<kira_wire::gitreview::LineRange> {
        record_ranges(self.state, self.line_count, &self.ranges)
    }
}

impl Reviewed for WorkingRecord {
    fn source(&self) -> RemovedSource {
        RemovedSource {
            origin: Origin::Working,
            path: self.path.clone(),
            reviewed_at: self.reviewed_at,
            reviewed_at_sha: self.head_sha.clone(),
            snapshot_key: self.content_hash.clone(),
            content_kind: self.content_kind,
        }
    }

    fn state(&self) -> ReviewState {
        self.state
    }

    fn lines(&self) -> Vec<kira_wire::gitreview::LineRange> {
        record_ranges(self.state, self.line_count, &self.ranges)
    }
}

/// Whether anything of the record can be found missing later.
fn reviewed_something(kind: ContentKind, record: &impl Reviewed) -> bool {
    match kind {
        ContentKind::Text => !record.lines().is_empty(),
        ContentKind::Binary | ContentKind::TooLarge => record.state() == ReviewState::Full,
        ContentKind::Absent => false,
    }
}

impl RepoReview {
    /// Stores what `gone` says left the record. A failure is logged: the mark goes on.
    pub(crate) async fn keep_removed(
        &self,
        call: &Call,
        branch: &str,
        record: &impl Reviewed,
        snapshot: Vec<u8>,
        gone: Gone<'_>,
    ) {
        let source = record.source();
        let (ctx, store, repo) = (&call.ctx, self.store(), self.repo());
        let kept = match source.content_kind {
            ContentKind::Text => {
                let mut lines = record.lines();
                if !gone.absent && !gone.unreadable {
                    lines = deleted_ranges(&lines, gone.hunks);
                }
                if lines.is_empty() {
                    return;
                }
                store
                    .capture_removed(ctx, repo, branch, source, lines, snapshot)
                    .await
            }
            ContentKind::Binary | ContentKind::TooLarge
                if record.state() == ReviewState::Full && gone.absent =>
            {
                store.capture_removed_file(ctx, repo, branch, source).await
            }
            _ => return,
        };
        if let Err(error) = kept {
            tracing::warn!(repo, branch, %error, "gitreview: capture removed lines");
        }
    }

    /// Captures reviewed lines gone from the tip, then lists the blocks not dismissed.
    pub async fn removed(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<ReviewRemovedResult, ReviewError> {
        if let Err(error) = self.capture_committed(call, base, branch).await {
            if call.ctx.is_cancelled() {
                return Err(error);
            }
            tracing::warn!(repo = self.repo(), branch, %error, "gitreview: capture removed lines");
        }
        let stored = self.store().removed(&call.ctx, self.repo(), branch).await?;
        Ok(ReviewRemovedResult {
            entries: stored.into_iter().map(entry).collect(),
        })
    }

    /// Hides blocks of the branch for good.
    pub async fn dismiss_removed(
        &self,
        call: &Call,
        branch: &str,
        ids: Vec<String>,
    ) -> Result<usize, ReviewError> {
        self.store()
            .dismiss_removed(&call.ctx, self.repo(), branch, ids)
            .await
    }

    async fn capture_committed(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<(), ReviewError> {
        let (range, records) = self.range_records(call, base, branch).await?;
        let renamed: BTreeMap<&str, &str> = range
            .files
            .iter()
            .filter_map(|file| {
                let from = rename_source(&records, &file.change)?;
                Some((from, file.change.path.as_str()))
            })
            .collect();
        // By path, so ids come in one order.
        let reviewed: Vec<&FileRecord> = records
            .values()
            .filter(|record| reviewed_something(record.content_kind, *record))
            .collect();
        let current: Vec<String> = reviewed
            .iter()
            .map(|record| {
                let now = renamed.get(record.path.as_str());
                now.map_or_else(|| record.path.clone(), |&path| path.to_owned())
            })
            .collect();
        let tip = range.branch_tip.as_str();
        let oids = self.entry.blob_oids(call, tip, &current).await?;
        for ((record, path), oid) in reviewed.into_iter().zip(current).zip(oids) {
            let oid = oid.unwrap_or_default();
            let key = if oid.is_empty() { ABSENT } else { &oid }.to_owned();
            if oid == record.blob_oid || key == record.removal_checked {
                continue;
            }
            let (branch, tip, listed) = (branch.to_owned(), tip.to_owned(), record.clone());
            self.run_to_end(call, async move |review, call| {
                review
                    .capture_record(&call, &branch, &tip, &listed, &path, &key)
                    .await
            })
            .await?;
        }
        Ok(())
    }

    async fn capture_record(
        &self,
        call: &Call,
        branch: &str,
        tip: &str,
        listed: &FileRecord,
        current: &str,
        key: &str,
    ) -> Result<(), ReviewError> {
        let _file = self.hub.files.lock(self.key(branch, &listed.path)).await;
        let found = self
            .store()
            .record(&call.ctx, self.repo(), branch, &listed.path)
            .await?;
        // A mark made meanwhile captured for itself.
        let Some((record, snapshot)) =
            found.filter(|(record, _)| record.reviewed_at == listed.reviewed_at)
        else {
            return Ok(());
        };
        let snapshot = snapshot.unwrap_or_default();
        if current == record.path {
            let delta = file_delta(&self.entry, call, branch, &record, &snapshot, tip).await?;
            let gone = Gone::committed(&delta);
            self.keep_removed(call, branch, &record, snapshot, gone)
                .await;
        } else if record.content_kind == ContentKind::Text {
            // Renamed with edits: compare with the text under the new name.
            let content = match read_blob(&self.entry, call, tip, current).await? {
                Blob::Found { data, .. } => Some(data),
                Blob::Missing => Some(Vec::new()),
                Blob::TooLarge { .. } => None,
            };
            let readable =
                content.filter(|data| !looks_binary(data) && data.len() <= MAX_SNAPSHOT_BYTES);
            let body = match readable {
                Some(data) => Some(content_delta(&self.entry, call, snapshot.clone(), data).await?),
                None => None,
            };
            let gone = Gone {
                hunks: body.as_ref().map_or(&[], |body| &body.hunks),
                absent: false,
                unreadable: body.as_ref().is_none_or(unparsed),
            };
            self.keep_removed(call, branch, &record, snapshot, gone)
                .await;
        }
        let source = (Origin::Commit, record.path.as_str(), record.reviewed_at);
        self.store()
            .set_removal_checked(&call.ctx, self.repo(), branch, source, key)
            .await
    }

    /// [`RepoReview::removed`]'s capture for uncommitted records; `read` answers the worktree.
    pub(crate) async fn capture_working(
        &self,
        call: &Call,
        branch: &str,
        read: impl AsyncFn(&str) -> Result<Content, ReviewError>,
    ) -> Result<(), ReviewError> {
        let records = self
            .store()
            .working_records(&call.ctx, self.repo(), branch)
            .await?;
        for listed in records.values() {
            if !reviewed_something(listed.content_kind, listed) {
                continue;
            }
            let current = read(&listed.path).await?;
            let key = match current.kind {
                ContentKind::Absent => ABSENT,
                _ => &current.hash,
            };
            if current.hash == listed.content_hash || key == listed.removal_checked {
                continue;
            }
            let _file = self.hub.files.lock(self.key(branch, &listed.path)).await;
            let found = self
                .store()
                .working_record(&call.ctx, self.repo(), branch, &listed.path)
                .await?;
            let Some((record, snapshot)) =
                found.filter(|(record, _)| record.reviewed_at == listed.reviewed_at)
            else {
                continue;
            };
            let snapshot = snapshot.unwrap_or_default();
            let text =
                record.content_kind == ContentKind::Text && current.kind == ContentKind::Text;
            let body = match text {
                true => Some(
                    content_delta(&self.entry, call, snapshot.clone(), current.text.clone())
                        .await?,
                ),
                false => None,
            };
            let gone = Gone {
                hunks: body.as_ref().map_or(&[], |body| &body.hunks),
                absent: current.kind != ContentKind::Text,
                unreadable: body.as_ref().is_some_and(unparsed),
            };
            let absent = current.kind == ContentKind::Absent;
            let gone = match record.content_kind {
                ContentKind::Text => gone,
                _ => Gone { absent, ..gone },
            };
            self.keep_removed(call, branch, &record, snapshot, gone)
                .await;
            let source = (Origin::Working, record.path.as_str(), record.reviewed_at);
            self.store()
                .set_removal_checked(&call.ctx, self.repo(), branch, source, key)
                .await?;
        }
        Ok(())
    }
}

/// The first [`MAX_TEXT_BYTES`] of `text`, cut after a line.
fn capped(text: &[u8]) -> (String, bool) {
    if text.len() <= MAX_TEXT_BYTES {
        return (String::from_utf8_lossy(text).into_owned(), false);
    }
    let head = &text[..MAX_TEXT_BYTES];
    let end = head.iter().rposition(|&byte| byte == b'\n');
    let head = &head[..end.map_or(head.len(), |at| at + 1)];
    let valid = head.utf8_chunks().map(|chunk| chunk.valid()).collect();
    (valid, true)
}

fn entry(block: RemovedBlock) -> ReviewRemovedEntry {
    let (text, truncated) = match block.text.as_deref().map(capped) {
        Some((text, truncated)) => (Some(text), truncated),
        None => (None, false),
    };
    ReviewRemovedEntry {
        id: block.id,
        origin: block.origin.as_str().to_owned(),
        path: block.path,
        reviewed_at: block.reviewed_at,
        reviewed_at_sha: block.reviewed_at_sha,
        content_kind: block.content_kind.as_str().to_owned(),
        range: block.range,
        text,
        truncated,
        removed_at: block.removed_at,
    }
}
