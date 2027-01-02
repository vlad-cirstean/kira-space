//! The files of a range with what was reviewed of each, and one file's stored text.

use std::collections::BTreeMap;

use kira_svc_gitclient::Call;
use kira_wire::gitsession::{
    RangeFilesResult, ReviewFileEntry, ReviewFileStatus, ReviewSnapshotResult,
};
use kira_wire::porcelain::{FileChange, FileChangeKind};

use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::records::{ContentKind, FileRecord, ReviewState, WorkingRecord};

/// The wire status of a record; one with no range left reads as none.
fn status(
    state: ReviewState,
    no_ranges: bool,
    at: i64,
    sha: &str,
    changed: bool,
) -> ReviewFileStatus {
    let kind = match state {
        ReviewState::Full => "full",
        ReviewState::Partial if no_ranges => "none",
        ReviewState::Partial => "partial",
    };
    ReviewFileStatus {
        kind: kind.to_owned(),
        changed_since_review: changed && kind != "none",
        reviewed_at: Some(at),
        reviewed_at_sha: Some(sha.to_owned()),
    }
}

pub(crate) fn unreviewed() -> ReviewFileStatus {
    ReviewFileStatus {
        kind: "none".to_owned(),
        ..ReviewFileStatus::default()
    }
}

pub(crate) fn committed_status(record: &FileRecord, changed: bool) -> ReviewFileStatus {
    status(
        record.state,
        record.ranges.is_empty(),
        record.reviewed_at,
        &record.reviewed_at_sha,
        changed,
    )
}

pub(crate) fn working_status(record: &WorkingRecord, changed: bool) -> ReviewFileStatus {
    status(
        record.state,
        record.ranges.is_empty(),
        record.reviewed_at,
        &record.head_sha,
        changed,
    )
}

/// The old path whose record a renamed file may take over, once their blobs prove equal.
pub(crate) fn rename_source<'a>(
    records: &BTreeMap<String, FileRecord>,
    change: &'a FileChange,
) -> Option<&'a str> {
    if change.kind != FileChangeKind::RENAMED || records.contains_key(&change.path) {
        return None;
    }
    let from = change.original_path.as_deref()?;
    records.contains_key(from).then_some(from)
}

impl RepoReview {
    /// `review.files`: "changed since reviewed" costs one batched blob check, no diff.
    pub async fn files(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<RangeFilesResult, ReviewError> {
        Ok(self.range_records(call, base, branch).await?.0)
    }

    /// [`RepoReview::files`] and every record of the branch.
    pub(crate) async fn range_records(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<(RangeFilesResult, BTreeMap<String, FileRecord>), ReviewError> {
        let (tip, merge_base) = self.range(call, base, branch).await?;
        let changes = self.entry.range_files(call, &merge_base, &tip).await?;
        let records = self.store().records(&call.ctx, self.repo(), branch).await?;
        let asked: Vec<String> = changes
            .iter()
            .filter(|change| {
                records.contains_key(&change.path) || rename_source(&records, change).is_some()
            })
            .map(|change| change.path.clone())
            .collect();
        let oids = self.entry.blob_oids(call, &tip, &asked).await?;
        let current: BTreeMap<String, String> = asked
            .into_iter()
            .zip(oids.into_iter().map(Option::unwrap_or_default))
            .collect();
        let files = changes
            .into_iter()
            .map(|change| {
                let oid = current.get(&change.path);
                let renamed = rename_source(&records, &change)
                    .and_then(|from| records.get(from))
                    .filter(|record| oid == Some(&record.blob_oid));
                let review = match records.get(&change.path).or(renamed) {
                    Some(record) => committed_status(record, oid != Some(&record.blob_oid)),
                    None => unreviewed(),
                };
                ReviewFileEntry { change, review }
            })
            .collect();
        self.touch(call, branch).await?;
        let result = RangeFilesResult {
            branch_tip: tip,
            merge_base,
            files,
        };
        Ok((result, records))
    }

    /// The text a file had when last reviewed, read from the store alone, so it outlives a
    /// rewritten branch. The kind is `none` without a record.
    pub async fn snapshot(
        &self,
        call: &Call,
        branch: &str,
        path: &str,
    ) -> Result<ReviewSnapshotResult, ReviewError> {
        let found = self
            .store()
            .record(&call.ctx, self.repo(), branch, path)
            .await?;
        let Some((record, content)) = found else {
            return Ok(ReviewSnapshotResult {
                kind: "none".to_owned(),
                text: None,
                reviewed_at_sha: None,
            });
        };
        let text = content
            .filter(|_| record.content_kind == ContentKind::Text)
            .map(|text| String::from_utf8_lossy(&text).into_owned());
        Ok(ReviewSnapshotResult {
            kind: record.content_kind.as_str().to_owned(),
            text,
            reviewed_at_sha: Some(record.reviewed_at_sha),
        })
    }
}
