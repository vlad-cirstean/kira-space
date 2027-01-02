//! Comments on a branch's files.

use kira_svc_gitclient::Call;
use kira_wire::gitreview::{CommentAnchor, LineRange};
use kira_wire::gitsession::{CommentEntry, CommentListResult};

use crate::anchor::{Memo, anchor_at, wire};
use crate::content::{Content, content_at};
use crate::entry::RepoReview;
use crate::error::ReviewError;
use crate::export::{format_comments, sort_anchored};
use crate::records::{Comment, CommentKind, CommentState, ContentKind, Origin};

/// A comment to write: the lines of one file and what is said of them.
pub struct Draft<'a> {
    pub path: &'a str,
    pub range: LineRange,
    pub body: &'a str,
    pub kind: CommentKind,
}

/// What a new comment is written on: the commit or head, and the content's identity there.
pub(crate) struct Written {
    pub(crate) origin: Origin,
    pub(crate) sha: String,
    pub(crate) identity: String,
}

impl RepoReview {
    pub(crate) async fn store_comment(
        &self,
        call: &Call,
        branch: &str,
        draft: Draft<'_>,
        content: Content,
        written: Written,
    ) -> Result<CommentEntry, ReviewError> {
        let Draft {
            path,
            range,
            body,
            kind,
        } = draft;
        if content.kind != ContentKind::Text {
            return Err(ReviewError::CommentNeedsText);
        }
        if range.end > content.lines() {
            return Err(ReviewError::CommentRangePastEnd);
        }
        let new = Comment {
            id: String::new(),
            path: path.to_owned(),
            range,
            body: body.to_owned(),
            anchor_sha: written.sha,
            anchor_blob_oid: written.identity,
            created_at: self.store().now(),
            kind,
            state: CommentState::Open,
            replies: Vec::new(),
            sent_at: None,
            origin: written.origin,
            anchor_content: match written.origin {
                Origin::Working => content.text,
                Origin::Commit => Vec::new(),
            },
        };
        let stored = self
            .store()
            .add_comment(&call.ctx, self.repo(), branch, new)
            .await?;
        let place = (CommentAnchor::EXACT, stored.range.clone());
        Ok(wire(stored, place))
    }

    /// `review.comment.add`, on the lines the file had at commit `at`.
    pub async fn add_comment(
        &self,
        call: &Call,
        branch: &str,
        at: &str,
        draft: Draft<'_>,
    ) -> Result<CommentEntry, ReviewError> {
        let (content, oid) = content_at(&self.entry, call, at, draft.path).await?;
        let written = Written {
            origin: Origin::Commit,
            sha: at.to_owned(),
            identity: oid,
        };
        self.store_comment(call, branch, draft, content, written)
            .await
    }

    /// `review.comment.list`, as of `at` or the branch's tip.
    pub async fn comments(
        &self,
        call: &Call,
        branch: &str,
        at: Option<&str>,
    ) -> Result<CommentListResult, ReviewError> {
        let at = match at {
            Some(at) => at.to_owned(),
            None => self.tip(call, branch).await?,
        };
        let stored = self
            .store()
            .comments(&call.ctx, self.repo(), branch)
            .await?;
        let mut memo = Memo::default();
        let mut comments = Vec::with_capacity(stored.len());
        for comment in stored {
            let place = anchor_at(&self.entry, call, &at, &comment, &mut memo).await?;
            comments.push(wire(comment, place));
        }
        sort_anchored(&mut comments);
        self.touch(call, branch).await?;
        Ok(CommentListResult { at, comments })
    }

    /// The commit the list is read at and its text for an agent.
    pub async fn export(
        &self,
        call: &Call,
        branch: &str,
        at: Option<&str>,
    ) -> Result<(String, String), ReviewError> {
        let listed = self.comments(call, branch, at).await?;
        Ok((listed.at, format_comments(branch, &listed.comments)))
    }

    /// The owner's reply, anchored at the tip. Once it is stored nothing here reports a failure:
    /// the owner would send it a second time.
    pub async fn reply(
        &self,
        call: &Call,
        branch: &str,
        id: &str,
        body: &str,
    ) -> Result<CommentEntry, ReviewError> {
        let comment = self
            .store()
            .user_reply(&call.ctx, self.repo(), branch, id, body)
            .await?;
        let anchored = async {
            let tip = self.tip(call, branch).await?;
            anchor_at(&self.entry, call, &tip, &comment, &mut Memo::default()).await
        };
        let place = anchored.await.unwrap_or_else(|error| {
            tracing::warn!(branch, %error, "gitreview: anchor replied comment");
            (CommentAnchor::STALE, comment.range.clone())
        });
        if let Err(error) = self.touch(call, branch).await {
            tracing::warn!(branch, %error, "gitreview: touch review session");
        }
        Ok(wire(comment, place))
    }

    pub async fn edit_comment(
        &self,
        call: &Call,
        branch: &str,
        id: &str,
        body: &str,
        kind: CommentKind,
    ) -> Result<bool, ReviewError> {
        let changed = self
            .store()
            .edit_comment(&call.ctx, self.repo(), branch, id, body, kind)
            .await?;
        self.touch(call, branch).await?;
        Ok(changed)
    }

    pub async fn set_comment_state(
        &self,
        call: &Call,
        branch: &str,
        id: &str,
        state: CommentState,
    ) -> Result<bool, ReviewError> {
        let changed = self
            .store()
            .set_comment_state(&call.ctx, self.repo(), branch, id, state)
            .await?;
        self.touch(call, branch).await?;
        Ok(changed)
    }

    pub async fn remove_comment(
        &self,
        call: &Call,
        branch: &str,
        id: &str,
    ) -> Result<bool, ReviewError> {
        let removed = self
            .store()
            .remove_comment(&call.ctx, self.repo(), branch, id)
            .await?;
        self.touch(call, branch).await?;
        Ok(removed)
    }

    pub async fn clear_comments(&self, call: &Call, branch: &str) -> Result<usize, ReviewError> {
        let cleared = self
            .store()
            .clear_comments(&call.ctx, self.repo(), branch)
            .await?;
        self.touch(call, branch).await?;
        Ok(cleared)
    }
}
