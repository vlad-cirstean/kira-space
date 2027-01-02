//! Pull requests over REST.

use kira_base::percent::query_escape;
use kira_service::Ctx;
use serde::Deserialize;

use super::client::{Client, repo_path};
use crate::{Answer, ChangeRequest, Repo, links};

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawOwner {
    login: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawHeadRepo {
    owner: RawOwner,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawHead {
    #[serde(rename = "ref")]
    name: String,
    sha: String,
    /// `null` once the source repository is deleted.
    repo: Option<RawHeadRepo>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawBase {
    #[serde(rename = "ref")]
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct RawPull {
    number: i64,
    title: String,
    html_url: String,
    state: String,
    draft: bool,
    merged_at: Option<String>,
    head: RawHead,
    base: RawBase,
    updated_at: String,
    user: Option<RawUser>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawUser {
    login: String,
}

/// `merged`, `draft`, `open` or `closed`; `merged_at` wins.
fn derive_state(state: &str, draft: bool, merged_at: Option<&str>) -> &'static str {
    match state {
        _ if merged_at.is_some_and(|at| !at.is_empty()) => "merged",
        "open" if draft => "draft",
        "open" => "open",
        _ => "closed",
    }
}

pub(super) fn unix_millis(rfc3339: &str) -> i64 {
    rfc3339
        .parse::<jiff::Timestamp>()
        .map_or(0, jiff::Timestamp::as_millisecond)
}

impl RawPull {
    /// The author's login; empty for a deleted account.
    pub(super) fn author(&self) -> String {
        self.user
            .as_ref()
            .map_or_else(String::new, |u| u.login.clone())
    }

    pub(super) fn change_request(self) -> ChangeRequest {
        let state = derive_state(&self.state, self.draft, self.merged_at.as_deref());
        ChangeRequest {
            number: self.number,
            title: self.title,
            url: self.html_url,
            state: state.into(),
            head_ref: self.head.name,
            head_sha: self.head.sha,
            head_owner: self.head.repo.map_or_else(String::new, |r| r.owner.login),
            base_ref: self.base.name,
            updated_at: unix_millis(&self.updated_at),
            draft: state == "draft",
            ..ChangeRequest::default()
        }
    }
}

fn all(raw: Vec<RawPull>) -> Vec<ChangeRequest> {
    raw.into_iter().map(RawPull::change_request).collect()
}

/// The rate limit arithmetic assumes at most this many pages of 100 open pull requests.
const MAX_OPEN_PAGES: u32 = 3;
const PER_PAGE: usize = 100;

impl Client {
    async fn pulls(&self, ctx: &Ctx, host: &str, path: &str) -> Answer<Vec<RawPull>> {
        self.get(ctx, host, path).await
    }

    /// The one lookup that finds a pull request opened from a fork.
    pub(super) async fn for_commit(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        sha: &str,
    ) -> Answer<Vec<ChangeRequest>> {
        // `sha` comes from the caller and `gh api` parses the path as a URL, so keep one segment.
        let path = format!(
            "repos/{}/commits/{}/pulls?per_page=10",
            repo_path(repo),
            links::path_escape(sha)
        );
        self.pulls(ctx, &repo.host, &path).await.map(all)
    }

    /// `state=all` reports a pull request closed since.
    pub(super) async fn for_branch(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        branch: &str,
    ) -> Answer<Vec<ChangeRequest>> {
        // Both halves are escaped: "feature/a+b" decodes on the server as "feature/a b".
        let path = format!(
            "repos/{}/pulls?head={}:{}&state=all&sort=updated&direction=desc&per_page=5",
            repo_path(repo),
            query_escape(&repo.owner),
            query_escape(branch)
        );
        self.pulls(ctx, &repo.host, &path).await.map(all)
    }

    /// Up to three pages, stopping at the first short one. A later page that fails leaves the
    /// pages already read: a hiccup of GitHub never blocks git.
    pub(super) async fn open(&self, ctx: &Ctx, repo: &Repo) -> Answer<Vec<ChangeRequest>> {
        let mut found = Vec::new();
        for page in 1..=MAX_OPEN_PAGES {
            let path = format!(
                "repos/{}/pulls?state=open&sort=updated&direction=desc&per_page={PER_PAGE}&page={page}",
                repo_path(repo)
            );
            let raw = match self.pulls(ctx, &repo.host, &path).await {
                Ok(raw) => raw,
                Err(status) if page == 1 => return Err(status),
                Err(_) => break,
            };
            let short = raw.len() < PER_PAGE;
            found.extend(all(raw));
            if short {
                break;
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_time_wins_over_state_and_draft() {
        let at = Some("2026-01-01T00:00:00Z");
        for (state, draft, merged_at, want) in [
            ("open", true, at, "merged"),
            ("closed", false, at, "merged"),
            ("open", true, None, "draft"),
            ("open", false, None, "open"),
            ("closed", false, None, "closed"),
            ("open", false, Some(""), "open"),
        ] {
            assert_eq!(
                derive_state(state, draft, merged_at),
                want,
                "{state} {draft}"
            );
        }
    }
}
