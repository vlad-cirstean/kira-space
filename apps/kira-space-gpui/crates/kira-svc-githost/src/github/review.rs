//! Reviews and comments.

use kira_service::Ctx;

use super::client::{Client, Var, repo_path};
use super::pr::RawPull;
use crate::{
    Answer, Kind, LineComment, REVIEW_APPROVE, REVIEW_COMMENT, REVIEW_REQUEST_CHANGES, Repo,
    Review, ReviewTarget, Status,
};

fn review_event(event: &str) -> Option<&'static str> {
    match event {
        REVIEW_APPROVE => Some("APPROVE"),
        REVIEW_COMMENT => Some("COMMENT"),
        REVIEW_REQUEST_CHANGES => Some("REQUEST_CHANGES"),
        _ => None,
    }
}

impl Client {
    pub(super) async fn pull(&self, ctx: &Ctx, repo: &Repo, number: i64) -> Answer<RawPull> {
        let path = format!("repos/{}/pulls/{number}", repo_path(repo));
        self.get(ctx, &repo.host, &path).await
    }

    pub(super) async fn pull_for_review(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
    ) -> Answer<ReviewTarget> {
        let raw = self.pull(ctx, repo, number).await?;
        let author = raw.author();
        let pull = raw.change_request();
        Ok(ReviewTarget {
            title: pull.title,
            state: pull.state,
            head_sha: pull.head_sha,
            author,
        })
    }

    /// Creates and submits a review in one call.
    pub(super) async fn submit_review(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
        review: &Review,
    ) -> Answer<()> {
        let Some(event) = review_event(&review.event) else {
            let reason = format!("unknown review event {}", review.event);
            return Err(Box::new(Status::new(Kind::Forbidden, &repo.host, reason)));
        };
        let mut fields = vec![
            Var::Str("event", event),
            Var::Str("commit_id", &review.commit_sha),
        ];
        if !review.body.is_empty() {
            fields.push(Var::Str("body", &review.body));
        }
        let path = format!("repos/{}/pulls/{number}/reviews", repo_path(repo));
        self.post(ctx, &repo.host, &path, &fields).await
    }

    /// A comment on the conversation.
    pub(super) async fn comment_on_pull(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
        body: &str,
    ) -> Answer<()> {
        let path = format!("repos/{}/issues/{number}/comments", repo_path(repo));
        self.post(ctx, &repo.host, &path, &[Var::Str("body", body)])
            .await
    }

    /// A review comment on lines of one file, right side.
    pub(super) async fn comment_on_lines(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
        comment: &LineComment,
    ) -> Answer<()> {
        let mut fields = vec![
            Var::Str("body", &comment.body),
            Var::Str("commit_id", &comment.commit_sha),
            Var::Str("path", &comment.path),
            Var::Str("side", "RIGHT"),
            Var::Int("line", comment.end),
        ];
        if comment.start < comment.end {
            fields.push(Var::Int("start_line", comment.start));
            fields.push(Var::Str("start_side", "RIGHT"));
        }
        let path = format!("repos/{}/pulls/{number}/comments", repo_path(repo));
        self.post(ctx, &repo.host, &path, &fields).await
    }
}
