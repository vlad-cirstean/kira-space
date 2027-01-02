//! One file of a range: what changed since its review, or the whole range's patch.

use kira_svc_gitclient::Call;
use kira_wire::gitsession::ReviewFileDiffResult;

use crate::content::content_at;
use crate::delta::{file_delta, record_ranges};
use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::project::project_ranges;

/// Which patch the answer carries. The reviewed ranges are the same for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMode {
    SinceReview,
    Range,
}

impl RepoReview {
    /// `review.fileDiff`, and the size of the raw patch behind the body, which the caller's own
    /// limit reads.
    pub async fn file_diff(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
        path: &str,
        mode: DiffMode,
    ) -> Result<(ReviewFileDiffResult, u64), ReviewError> {
        let (tip, merge_base) = self.range(call, base, branch).await?;
        let found = self
            .store()
            .record(&call.ctx, self.repo(), branch, path)
            .await?;
        let whole = || self.entry.commit_patch(call, &merge_base, &tip, path);
        let Some((record, snapshot)) = found else {
            // Everything in the range changed since a review that never was.
            let patch = whole().await?;
            let (content, _) = content_at(&self.entry, call, &tip, path).await?;
            let result = ReviewFileDiffResult {
                path: path.to_owned(),
                delta_source: "noSnapshot".to_owned(),
                body: patch.body,
                reviewed_ranges: Vec::new(),
                line_count: content.lines(),
                reviewed_at_sha: None,
            };
            return Ok((result, patch.bytes));
        };
        let snapshot = snapshot.unwrap_or_default();
        let delta = file_delta(&self.entry, call, branch, &record, &snapshot, &tip).await?;
        let reviewed = record_ranges(record.state, record.line_count, &record.ranges);
        let reviewed_ranges = project_ranges(&reviewed, &delta.body.hunks, delta.line_count);
        let (body, bytes) = match mode {
            DiffMode::SinceReview => {
                let bytes = u64::try_from(delta.body.bytes).unwrap_or_default();
                (delta.body, bytes)
            }
            DiffMode::Range => {
                let patch = whole().await?;
                (patch.body, patch.bytes)
            }
        };
        let result = ReviewFileDiffResult {
            path: path.to_owned(),
            delta_source: delta.source.to_owned(),
            body,
            reviewed_ranges,
            line_count: delta.line_count,
            reviewed_at_sha: Some(record.reviewed_at_sha),
        };
        Ok((result, bytes))
    }
}
