//! Marking and unmarking committed files.

use std::collections::BTreeMap;

use kira_svc_gitclient::Call;
use kira_wire::gitreview::LineRange;

use crate::content::content_at;
use crate::delta::{file_delta, normalize_state, record_ranges};
use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::project::project_ranges;
use crate::ranges::{subtract, union};
use crate::records::{ContentKind, FileRecord, Put, ReviewState};
use crate::removed::Gone;

/// One chunk of [`RepoReview::mark_many`] is one transaction: this many paths or this much text.
const CHUNK_PATHS: usize = 256;
const CHUNK_BYTES: usize = 16 << 20;

impl RepoReview {
    /// `review.mark`; no ranges mean the whole file.
    pub async fn mark(
        &self,
        call: &Call,
        branch: &str,
        path: &str,
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
    ) -> Result<FileRecord, ReviewError> {
        let (branch, path) = (branch.to_owned(), path.to_owned());
        self.run_to_end(call, async move |review, call| {
            let _file = review.hub.files.lock(review.key(&branch, &path)).await;
            let tip = review.tip(&call, &branch).await?;
            review
                .mark_at(&call, &tip, &branch, &path, reviewed, ranges)
                .await
        })
        .await
    }

    /// [`RepoReview::mark`] of whole files, in the order asked. A caller that cancels keeps the
    /// chunks already written.
    pub async fn mark_many(
        &self,
        call: &Call,
        branch: &str,
        paths: Vec<String>,
        reviewed: bool,
    ) -> Result<Vec<FileRecord>, ReviewError> {
        let tip = self.tip(call, branch).await?;
        let mut order = paths.clone();
        order.sort();
        order.dedup();
        let mut done: BTreeMap<String, FileRecord> = BTreeMap::new();
        let mut from = 0;
        while from < order.len() {
            if call.ctx.is_cancelled() {
                return Err(ReviewError::Git(kira_svc_gitsession::cat_error(
                    kira_svc_gitclient::catfile::CatError::Cancelled,
                )));
            }
            let chunk = order[from..order.len().min(from + CHUNK_PATHS)].to_vec();
            let (tip, branch) = (tip.clone(), branch.to_owned());
            let written = self
                .run_to_end(call, async move |review, call| {
                    review
                        .mark_chunk(&call, &tip, &branch, chunk, reviewed)
                        .await
                })
                .await?;
            from += written.len();
            done.extend(written.into_iter().map(|one| (one.path.clone(), one)));
        }
        Ok(paths
            .iter()
            .filter_map(|path| done.get(path).cloned())
            .collect())
    }

    /// Writes paths until the byte budget is full, at least one, under all their locks.
    async fn mark_chunk(
        &self,
        call: &Call,
        tip: &str,
        branch: &str,
        paths: Vec<String>,
        reviewed: bool,
    ) -> Result<Vec<FileRecord>, ReviewError> {
        let keys = paths.iter().map(|path| self.key(branch, path)).collect();
        let _files = self.hub.files.lock_all(keys).await;
        let mut items = Vec::new();
        let mut size = 0;
        for path in &paths {
            let item = self
                .prepare(call, tip, branch, path, reviewed, None)
                .await?;
            size += item.content.len();
            items.push(item);
            if size >= CHUNK_BYTES {
                break;
            }
        }
        let records = items.iter().map(|item| item.record.clone()).collect();
        self.store()
            .put_many(&call.ctx, self.repo(), branch, items)
            .await?;
        Ok(records)
    }

    /// A mark against `tip`. The caller holds the file's lock.
    pub(crate) async fn mark_at(
        &self,
        call: &Call,
        tip: &str,
        branch: &str,
        path: &str,
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
    ) -> Result<FileRecord, ReviewError> {
        let item = self
            .prepare(call, tip, branch, path, reviewed, ranges)
            .await?;
        let record = item.record.clone();
        self.store()
            .put_many(&call.ctx, self.repo(), branch, vec![item])
            .await?;
        Ok(record)
    }

    /// The record a mark writes. Reviewed lines the file lost since the old one are captured
    /// first: the write replaces the text they are read from.
    async fn prepare(
        &self,
        call: &Call,
        tip: &str,
        branch: &str,
        path: &str,
        reviewed: bool,
        ranges: Option<Vec<LineRange>>,
    ) -> Result<Put<FileRecord>, ReviewError> {
        let (content, oid) = content_at(&self.entry, call, tip, path).await?;
        if ranges.is_some() && content.kind != ContentKind::Text {
            return Err(ReviewError::RangedMarkNeedsText);
        }
        let found = self
            .store()
            .record(&call.ctx, self.repo(), branch, path)
            .await?;
        let mut line_count = content.lines();
        let mut existing = Vec::new();
        if let Some((record, snapshot)) = found {
            let snapshot = snapshot.unwrap_or_default();
            let delta = file_delta(&self.entry, call, branch, &record, &snapshot, tip).await?;
            let gone = Gone::committed(&delta);
            self.keep_removed(call, branch, &record, snapshot, gone)
                .await;
            let old = record_ranges(record.state, record.line_count, &record.ranges);
            existing = project_ranges(&old, &delta.body.hunks, delta.line_count);
            if content.kind == ContentKind::Text {
                line_count = delta.line_count;
            }
        }
        // No ranges mean the whole file: expanding a file of no lines would read as partial.
        let (state, ranges) = match ranges {
            None if reviewed => (ReviewState::Full, Vec::new()),
            None => (ReviewState::Partial, Vec::new()),
            Some(given) => {
                let given = project_ranges(&given, &[], line_count);
                let next = if reviewed {
                    union(&existing, &given)
                } else {
                    subtract(&existing, &given)
                };
                normalize_state(next, line_count)
            }
        };
        let content_bytes = i64::try_from(content.text.len()).unwrap_or(i64::MAX);
        Ok(Put {
            record: FileRecord {
                path: path.to_owned(),
                state,
                reviewed_at_sha: tip.to_owned(),
                reviewed_at: self.store().now(),
                blob_oid: oid,
                content_kind: content.kind,
                content_bytes,
                line_count,
                ranges,
                removal_checked: String::new(),
            },
            content: content.text,
        })
    }
}
