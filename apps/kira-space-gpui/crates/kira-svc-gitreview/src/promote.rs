//! Carrying uncommitted review state onto the commits that took it.

use std::collections::{BTreeMap, BTreeSet};

use kira_svc_gitclient::Call;

use crate::anchor::envelope;
use crate::content::{Content, blob_oid, content_at};
use crate::delta::{added_lines, content_delta, normalize_state, record_ranges};
use crate::error::ReviewError;
use crate::project::project_ranges;
use crate::ranges::{intersect, subtract};
use crate::records::{Comment, ContentKind, Origin, Put, ReviewState, WorkingRecord};
use crate::working::WorkingReview;

/// A path on the commit the worktree is at.
struct Tip {
    sha: String,
    content: Content,
    oid: String,
}

impl WorkingReview {
    /// Moves marks and comments the head has since committed, and answers the paths that moved. A
    /// path moves only when its blob differs from the one the mark was made over.
    pub async fn promote(&self, call: &Call) -> Result<Vec<String>, ReviewError> {
        let tip = self.head.clone();
        if tip.is_empty() {
            return Ok(Vec::new());
        }
        let review = &self.review;
        let records = review
            .store()
            .working_records(&call.ctx, review.repo(), &self.branch)
            .await?;
        let stored = review
            .store()
            .comments(&call.ctx, review.repo(), &self.branch)
            .await?;
        let mut paths: BTreeSet<String> = records.into_keys().collect();
        let mut comments: BTreeMap<String, Vec<Comment>> = BTreeMap::new();
        for comment in stored {
            if comment.origin == Origin::Working {
                paths.insert(comment.path.clone());
                comments
                    .entry(comment.path.clone())
                    .or_default()
                    .push(comment);
            }
        }
        let mut moved = Vec::new();
        for path in paths {
            let (branch, sha, name) = (self.branch.clone(), tip.clone(), path.clone());
            let on_path = comments.remove(&path).unwrap_or_default();
            let changed = review.run_to_end(call, async move |review, call| {
                let _file = review.hub.files.lock(review.key(&branch, &name)).await;
                let (content, oid) = content_at(&review.entry, &call, &sha, &name).await?;
                let tip = Tip { sha, content, oid };
                let marks = review.promote_marks(&call, &branch, &name, &tip).await?;
                let moved = review
                    .promote_comments(&call, &branch, on_path, &tip)
                    .await?;
                Ok(marks || moved)
            });
            if changed.await? {
                moved.push(path);
            }
        }
        Ok(moved)
    }
}

impl crate::entry::RepoReview {
    /// Whether the file at `tip` differs from the one at `anchor`, the head it was reviewed over.
    async fn committed_since(
        &self,
        call: &Call,
        anchor: &str,
        tip: &Tip,
        path: &str,
    ) -> Result<bool, ReviewError> {
        if anchor.is_empty() {
            return Ok(true);
        }
        if anchor == tip.sha {
            return Ok(false);
        }
        Ok(blob_oid(&self.entry, call, anchor, path).await? != tip.oid)
    }

    async fn promote_marks(
        &self,
        call: &Call,
        branch: &str,
        path: &str,
        tip: &Tip,
    ) -> Result<bool, ReviewError> {
        let found = self
            .store()
            .working_record(&call.ctx, self.repo(), branch, path)
            .await?;
        let Some((record, snapshot)) = found else {
            return Ok(false);
        };
        if !self
            .committed_since(call, &record.head_sha, tip, path)
            .await?
        {
            return Ok(false);
        }
        let snapshot = snapshot.unwrap_or_default();
        let delete = || {
            self.store()
                .delete_working(&call.ctx, self.repo(), branch, path)
        };
        if record.content_kind != ContentKind::Text {
            // A whole-file mark moves once the commit holds the same content.
            let same =
                tip.content.hash == record.content_hash && tip.content.kind == record.content_kind;
            if !same {
                self.keep_working(call, branch, record, snapshot, &tip.sha)
                    .await?;
                return Ok(false);
            }
            if record.state == ReviewState::Full {
                self.mark_at(call, &tip.sha, branch, path, true, None)
                    .await?;
            }
            delete().await?;
            return Ok(true);
        }

        // The marked lines that the commit added, in the numbers of the committed file.
        let head = match record.head_sha.as_str() {
            "" => Vec::new(),
            head => content_at(&self.entry, call, head, path).await?.0.text,
        };
        let added = content_delta(&self.entry, call, head, snapshot.clone()).await?;
        let reviewed = record_ranges(record.state, record.line_count, &record.ranges);
        let marked = intersect(&reviewed, &added_lines(&added.hunks));
        let exact = tip.content.kind == ContentKind::Text && tip.content.text == snapshot;
        let landed = if marked.is_empty() || tip.content.kind != ContentKind::Text {
            Vec::new()
        } else if exact {
            marked
        } else {
            let old = snapshot.clone();
            let body = content_delta(&self.entry, call, old, tip.content.text.clone()).await?;
            project_ranges(&marked, &body.hunks, tip.content.lines())
        };
        let moved = !landed.is_empty();
        if moved {
            let lines = Some(landed.clone());
            self.mark_at(call, &tip.sha, branch, path, true, lines)
                .await?;
        }
        if exact {
            delete().await?;
            return Ok(moved);
        }
        let mut remaining = reviewed;
        if moved {
            let old = tip.content.text.clone();
            let body = content_delta(&self.entry, call, old, snapshot.clone()).await?;
            let back = project_ranges(&landed, &body.hunks, record.line_count);
            remaining = subtract(&remaining, &back);
        }
        if remaining.is_empty() {
            delete().await?;
        } else {
            let (state, ranges) = normalize_state(remaining, record.line_count);
            let record = WorkingRecord {
                state,
                ranges,
                ..record
            };
            self.keep_working(call, branch, record, snapshot, &tip.sha)
                .await?;
        }
        Ok(moved)
    }

    /// Writes the record back as one made over `head`.
    async fn keep_working(
        &self,
        call: &Call,
        branch: &str,
        record: WorkingRecord,
        content: Vec<u8>,
        head: &str,
    ) -> Result<(), ReviewError> {
        let put = Put {
            record: WorkingRecord {
                head_sha: head.to_owned(),
                ..record
            },
            content,
        };
        self.store()
            .put_working(&call.ctx, self.repo(), branch, put)
            .await
    }

    async fn promote_comments(
        &self,
        call: &Call,
        branch: &str,
        comments: Vec<Comment>,
        tip: &Tip,
    ) -> Result<bool, ReviewError> {
        if tip.content.kind != ContentKind::Text {
            return Ok(false);
        }
        let mut hunks = BTreeMap::new();
        let mut moved = false;
        for comment in comments {
            if comment.anchor_content.is_empty()
                || !self
                    .committed_since(call, &comment.anchor_sha, tip, &comment.path)
                    .await?
            {
                continue;
            }
            let mut range = comment.range.clone();
            if comment.anchor_content != tip.content.text {
                let key = comment.anchor_blob_oid.clone();
                if !hunks.contains_key(&key) {
                    let old = comment.anchor_content.clone();
                    let new = tip.content.text.clone();
                    let body = content_delta(&self.entry, call, old, new).await?;
                    hunks.insert(key.clone(), body.hunks);
                }
                let on = hunks.get(&key).map_or(&[][..], Vec::as_slice);
                let found = project_ranges(
                    std::slice::from_ref(&comment.range),
                    on,
                    tip.content.lines(),
                );
                let Some(found) = envelope(&found) else {
                    continue;
                };
                range = found;
            }
            let place = (tip.sha.as_str(), tip.oid.as_str(), range);
            moved |= self
                .store()
                .promote_comment(&call.ctx, self.repo(), branch, &comment.id, place)
                .await?;
        }
        Ok(moved)
    }
}
