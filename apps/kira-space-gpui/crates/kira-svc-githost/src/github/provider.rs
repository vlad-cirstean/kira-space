//! The GitHub roles over [`Client`].

use std::sync::Arc;

use futures_util::future::{BoxFuture, ready};
use kira_service::Ctx;
use kira_wire::{clisetup, githost};
use serde::Deserialize;

use super::client::{Client, repo_path};
use super::discovery::Discovery;
use super::runner::{ExecRunner, Runner};
use super::{PRIMARY_HOST, link, remote};
use crate::cli::{CliOptions, shared_provider_methods};
use crate::links::{Url, ref_path};
use crate::{
    Answer, BranchLink, BranchLinks, ChangeRequest, ChangeRequestHead, ChangeRequestLinks,
    ChangeRequestPage, ChangeRequestSync, CliSetup, LINK_CHANGE_REQUEST, LINK_ISSUE, LineComment,
    LineComments, LinkDetail, LinkDetails, LinkForms, Provider, Repo, Review, ReviewTarget,
    Reviews, Status, Terms,
};

pub const ID: &str = "github";

const TERMS: Terms = Terms {
    label: "GitHub",
    change_request: "Pull request",
    change_request_noun: "pull request",
    change_request_short: "PR",
    cli: "GitHub CLI (gh)",
};

/// The `gh` seams.
pub type Options = CliOptions<dyn Runner>;

pub struct GitHub {
    client: Client,
}

impl GitHub {
    pub fn new(options: Options) -> Self {
        let (locator, runner, clock) = options.resolve("gh", || Arc::new(ExecRunner::default()));
        let discovery = Arc::new(Discovery::new(locator, runner.clone(), clock));
        Self {
            client: Client::new(discovery, runner),
        }
    }

    fn signed_in(&self, host: &str) -> bool {
        host.eq_ignore_ascii_case(PRIMARY_HOST)
            || self
                .client
                .discovery
                .hosts()
                .iter()
                .any(|h| h.eq_ignore_ascii_case(host))
    }

    /// Signed in, or listed by `gh`, from what is cached: never starts `gh`.
    fn known_host(&self, host: &str) -> bool {
        self.signed_in(host)
            || self
                .client
                .discovery
                .peek_configured_hosts()
                .iter()
                .any(|h| h.eq_ignore_ascii_case(host))
    }

    /// [`Self::known_host`]; an unknown host starts one background listing and reads as unclaimed
    /// until it lands.
    fn claims_link(&self, call: &Ctx, host: &str) -> bool {
        if self.signed_in(host) {
            return true;
        }
        self.client.discovery.warm_configured_hosts(call);
        self.known_host(host)
    }
}

impl Provider for GitHub {
    shared_provider_methods!();

    fn claims<'a>(&'a self, _: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, bool> {
        Box::pin(ready(self.signed_in(&repo.host)))
    }

    fn status<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, Status> {
        Box::pin(async move {
            let (_child, cancel) = call.cancellable();
            self.client.discovery.status(&cancel, &repo.host).await
        })
    }

    fn change_request_url(&self, repo: &Repo, number: i64) -> String {
        format!("{}/pull/{number}", self.repo_url(repo))
    }

    fn repo_url(&self, repo: &Repo) -> String {
        format!("https://{}/{}", repo.host, repo_path(repo))
    }

    fn branch_url(&self, repo: &Repo, branch: &str) -> String {
        format!("{}/tree/{}", self.repo_url(repo), ref_path(branch))
    }

    fn is_change_request_url<'a>(&'a self, _: &'a Ctx, url: &'a Url<'a>) -> BoxFuture<'a, bool> {
        let path = crate::links::unescape(url.path).unwrap_or_default();
        let parts: Vec<&str> = path.split('/').collect();
        let pull = matches!(parts.as_slice(), ["", owner, name, "pull", number]
            if link::is_name(owner) && link::is_name(name) && link::is_number(number));
        Box::pin(ready(url.https && pull && self.signed_in(url.authority)))
    }

    /// Offline: board renders call it, so it trusts hosts already known and never runs `gh`.
    fn parse_link(&self, raw: &str) -> Option<githost::Link> {
        let found = link::split_link(raw)?;
        if found.number <= 0 || !self.known_host(&found.repo.host) {
            return None;
        }
        let kind = if found.issue {
            LINK_ISSUE
        } else {
            LINK_CHANGE_REQUEST
        };
        Some(githost::Link {
            provider: ID.into(),
            kind: kind.into(),
            r#ref: format!("{}#{}", found.repo.name, found.number),
        })
    }

    fn link_details(&self) -> Option<&dyn LinkDetails> {
        Some(self)
    }

    fn link_forms(&self) -> Option<&dyn LinkForms> {
        Some(self)
    }
}

impl ChangeRequestSync for GitHub {
    fn page<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        cursor: &'a str,
        first: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestPage>> {
        Box::pin(self.client.pulls_page(call, repo, cursor, first))
    }

    fn probe<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        etag: &'a str,
    ) -> BoxFuture<'a, Answer<(bool, String)>> {
        Box::pin(self.client.probe(call, repo, etag))
    }

    fn checks<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        node_ids: &'a [String],
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>> {
        Box::pin(self.client.pulls_by_node_id(call, repo, node_ids))
    }
}

impl Reviews for GitHub {
    fn review_target<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ReviewTarget>> {
        Box::pin(self.client.pull_for_review(call, repo, number))
    }

    fn submit_review<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        review: &'a Review,
    ) -> BoxFuture<'a, Answer<()>> {
        Box::pin(self.client.submit_review(call, repo, number, review))
    }

    fn comment<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        body: &'a str,
    ) -> BoxFuture<'a, Answer<()>> {
        Box::pin(self.client.comment_on_pull(call, repo, number, body))
    }
}

impl LineComments for GitHub {
    fn comment_on_lines<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        comment: &'a LineComment,
    ) -> BoxFuture<'a, Answer<()>> {
        Box::pin(self.client.comment_on_lines(call, repo, number, comment))
    }
}

impl ChangeRequestLinks for GitHub {
    fn parse_change_request_link<'a>(
        &'a self,
        call: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<(Repo, i64)>> {
        Box::pin(async move {
            let found = self.parse_branch_link(call, raw).await?;
            (found.number > 0 && !found.issue).then_some((found.repo, found.number))
        })
    }
}

impl BranchLinks for GitHub {
    fn parse_branch_link<'a>(
        &'a self,
        call: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<BranchLink>> {
        let found = link::split_link(raw).filter(|f| self.claims_link(call, &f.repo.host));
        Box::pin(ready(found))
    }

    fn change_request_head<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestHead>> {
        Box::pin(async move {
            let raw = self.client.pull(call, repo, number).await?;
            let author = raw.author();
            Ok(ChangeRequestHead {
                request: raw.change_request(),
                author,
            })
        })
    }

    fn change_request_ref(&self, number: i64) -> String {
        format!("refs/pull/{number}/head")
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawIssue {
    title: String,
    html_url: String,
    pull_request: Option<serde::de::IgnoredAny>,
}

impl LinkDetails for GitHub {
    /// The issues endpoint serves both issues and pull requests.
    fn link_detail<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<LinkDetail>> {
        Box::pin(async move {
            let path = format!("repos/{}/issues/{number}", repo_path(repo));
            let raw: RawIssue = self.client.get(call, &repo.host, &path).await?;
            Ok(LinkDetail {
                url: raw.html_url,
                title: raw.title,
                change_request: raw.pull_request.is_some(),
            })
        })
    }
}

impl LinkForms for GitHub {
    fn expand_link(&self, text: &str) -> Option<String> {
        link::expand_link(text)
    }
}

impl CliSetup for GitHub {
    fn setup(&self) -> clisetup::Setup {
        let setup_step = |purpose: &str, command: &str| clisetup::Step {
            purpose: purpose.into(),
            command: command.into(),
            os: String::new(),
        };
        clisetup::Setup {
            docs_url: "https://cli.github.com".into(),
            steps: vec![
                setup_step("install", "brew install gh"),
                setup_step("login", "gh auth login"),
                setup_step("check", "gh auth status"),
            ],
        }
    }

    fn cli_status<'a>(&'a self, call: &'a Ctx, refresh: bool) -> BoxFuture<'a, Status> {
        Box::pin(async move {
            if refresh {
                self.client.discovery.forget(PRIMARY_HOST);
            }
            let (_child, cancel) = call.cancellable();
            self.client.discovery.status(&cancel, PRIMARY_HOST).await
        })
    }
}
