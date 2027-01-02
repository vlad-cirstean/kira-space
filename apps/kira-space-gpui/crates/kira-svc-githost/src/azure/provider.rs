//! The Azure Repos roles over [`Client`].

use std::sync::Arc;

use futures_util::future::{BoxFuture, ready};
use kira_base::percent::query_escape;
use kira_service::Ctx;
use kira_wire::{clisetup, githost};
use serde_json::{Value, json};

use super::client::{Client, LIST_PAGE, site};
use super::discovery::{Discovery, argv};
use super::errors::status;
use super::links::{Target, is_pull_request_url, parse_web, repo_web_url};
use super::map;
use super::remote::{self, HOST};
use super::runner::{ExecRunner, Runner};
use super::setup::setup;
use crate::cli::{CliOptions, shared_provider_methods};
use crate::links::Url;
use crate::{
    Answer, BranchLink, BranchLinks, ChangeRequest, ChangeRequestHead, ChangeRequestLinks,
    ChangeRequestPage, ChangeRequestSync, CliSetup, Kind, LINK_CHANGE_REQUEST, LINK_ISSUE,
    LineComment, LineComments, Provider, REVIEW_APPROVE, REVIEW_COMMENT, REVIEW_REQUEST_CHANGES,
    Repo, Review, ReviewTarget, Reviews, Status, Terms,
};

pub const ID: &str = "azure";

const TERMS: Terms = Terms {
    label: "Azure Repos",
    change_request: "Pull request",
    change_request_noun: "pull request",
    change_request_short: "PR",
    cli: "Azure CLI (az)",
};

/// The `az` seams.
pub type Options = CliOptions<dyn Runner>;

pub struct Azure {
    client: Client,
}

impl Azure {
    pub fn new(options: Options) -> Self {
        let (locator, runner, clock) = options.resolve("az", || Arc::new(ExecRunner));
        let discovery = Arc::new(Discovery::new(locator, runner.clone(), clock));
        Self {
            client: Client::new(discovery, runner),
        }
    }

    async fn org_status(&self, call: &Ctx, org: &str) -> Status {
        let (_child, cancel) = call.cancellable();
        self.client.discovery.status(&cancel, org).await
    }
}

impl Provider for Azure {
    shared_provider_methods!();

    fn claims<'a>(&'a self, _: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, bool> {
        Box::pin(ready(repo.host == HOST))
    }

    fn status<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, Status> {
        Box::pin(async move {
            match site(repo) {
                Ok(site) => self.org_status(call, &site.org).await,
                Err(status) => *status,
            }
        })
    }

    fn change_request_url(&self, repo: &Repo, number: i64) -> String {
        format!("{}/pullrequest/{number}", repo_web_url(repo))
    }

    fn repo_url(&self, repo: &Repo) -> String {
        repo_web_url(repo)
    }

    fn branch_url(&self, repo: &Repo, branch: &str) -> String {
        format!("{}?version=GB{}", repo_web_url(repo), query_escape(branch))
    }

    fn is_change_request_url<'a>(&'a self, _: &'a Ctx, url: &'a Url<'a>) -> BoxFuture<'a, bool> {
        Box::pin(ready(is_pull_request_url(url)))
    }

    fn parse_link(&self, raw: &str) -> Option<githost::Link> {
        let (repo, target) = parse_web(raw)?;
        let (kind, reference) = match target {
            Target::PullRequest(n) => (LINK_CHANGE_REQUEST, format!("{}!{n}", repo.name)),
            Target::WorkItem(n) => (LINK_ISSUE, format!("#{n}")),
            Target::Branch(_) => return None,
        };
        Some(githost::Link {
            provider: ID.into(),
            kind: kind.into(),
            r#ref: reference,
        })
    }
}

/// Azure stamps no update time on a pull request: the walk orders by id, `updated_at` is the
/// creation time, and the cursor is a skip count.
impl ChangeRequestSync for Azure {
    fn page<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        cursor: &'a str,
        first: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestPage>> {
        Box::pin(async move {
            let skip: u32 = match cursor {
                "" => 0,
                _ => cursor
                    .parse()
                    .map_err(|_| Box::new(status("", Kind::Forbidden, "invalid page cursor")))?,
            };
            let first = if (1..=LIST_PAGE).contains(&first) {
                first
            } else {
                LIST_PAGE
            };
            let (top, from) = (first.to_string(), skip.to_string());
            let extra = ["--status", "all", "--top", &top, "--skip", &from];
            let raw = self.client.pr_list(call, repo, &extra).await?;
            let read = raw.len() as i64;
            let items = raw
                .into_iter()
                .map(|p| {
                    let mut request = map::change_request(repo, p);
                    if request.state == "open" {
                        request.checks_state = "EXPECTED".into();
                    }
                    request
                })
                .collect();
            Ok(ChangeRequestPage {
                items,
                end_cursor: (i64::from(skip) + read).to_string(),
                has_next: read == first,
                ..ChangeRequestPage::default()
            })
        })
    }

    /// The newest pull request id: Azure has no conditional request, so one start is the probe.
    fn probe<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        etag: &'a str,
    ) -> BoxFuture<'a, Answer<(bool, String)>> {
        Box::pin(async move {
            let site = site(repo)?;
            let extra = [
                "--project",
                site.project,
                "--repository",
                &repo.name,
                "--status",
                "all",
                "--top",
                "1",
                "--query",
                "[0].pullRequestId",
            ];
            let args = argv(&["repos", "pr", "list"], &site.org, &extra);
            let out = self.client.call(call, &site.org, false, &args).await?;
            // `az` prints nothing for a query with no result.
            let newest = match out.trim_ascii() {
                b"" => None,
                text => serde_json::from_slice::<Option<i64>>(text).map_err(|_| {
                    let reason = super::errors::REASON_UNREADABLE;
                    Box::new(status(&site.org, Kind::Forbidden, reason))
                })?,
            };
            let found = newest.unwrap_or(0).to_string();
            Ok((etag.is_empty() || etag != found, found))
        })
    }

    fn checks<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        node_ids: &'a [String],
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>> {
        Box::pin(async move {
            let ids: Vec<i64> = node_ids
                .iter()
                .filter_map(|id| id.parse().ok().filter(|&n| n > 0))
                .collect();
            self.client.checks(call, repo, &ids).await
        })
    }
}

fn new_thread(body: &str) -> Value {
    json!({
        "comments": [{"parentCommentId": 0, "content": body, "commentType": 1}],
        "status": 1,
    })
}

impl Reviews for Azure {
    fn review_target<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ReviewTarget>> {
        Box::pin(async move {
            let raw = self.client.pr_show(call, repo, number).await?;
            let author = raw.author.clone().unwrap_or_default();
            let request = map::change_request(repo, raw);
            Ok(ReviewTarget {
                title: request.title,
                state: request.state,
                head_sha: request.head_sha,
                author,
            })
        })
    }

    /// The body goes as a thread, then the vote is cast; a vote carries no commit.
    fn submit_review<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        review: &'a Review,
    ) -> BoxFuture<'a, Answer<()>> {
        Box::pin(async move {
            let site = site(repo)?;
            let vote = match review.event.as_str() {
                REVIEW_APPROVE => Some("approve"),
                REVIEW_REQUEST_CHANGES => Some("wait-for-author"),
                REVIEW_COMMENT => None,
                event => {
                    let reason = format!("unknown review event {event}");
                    return Err(Box::new(status(&site.org, Kind::Forbidden, reason)));
                }
            };
            if !review.body.is_empty() {
                self.comment(call, repo, number, &review.body).await?;
            }
            let Some(vote) = vote else {
                return Ok(());
            };
            let id = number.to_string();
            let extra = ["--id", &id, "--vote", vote];
            let args = argv(&["repos", "pr", "set-vote"], &site.org, &extra);
            self.client
                .call(call, &site.org, true, &args)
                .await
                .map(drop)
        })
    }

    fn comment<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        body: &'a str,
    ) -> BoxFuture<'a, Answer<()>> {
        Box::pin(
            self.client
                .post_thread(call, repo, number, new_thread(body)),
        )
    }
}

impl LineComments for Azure {
    /// The thread is anchored on the right side; `commit_sha` is not sent, as threads attach to
    /// the latest iteration.
    fn comment_on_lines<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        comment: &'a LineComment,
    ) -> BoxFuture<'a, Answer<()>> {
        let mut thread = new_thread(&comment.body);
        thread["threadContext"] = json!({
            "filePath": format!("/{}", comment.path),
            "rightFileStart": {"line": comment.start, "offset": 1},
            "rightFileEnd": {"line": comment.end, "offset": comment.end_column},
        });
        Box::pin(self.client.post_thread(call, repo, number, thread))
    }
}

impl ChangeRequestLinks for Azure {
    fn parse_change_request_link<'a>(
        &'a self,
        _: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<(Repo, i64)>> {
        let found = match parse_web(raw) {
            Some((repo, Target::PullRequest(number))) => Some((repo, number)),
            _ => None,
        };
        Box::pin(ready(found))
    }
}

impl BranchLinks for Azure {
    fn parse_branch_link<'a>(
        &'a self,
        _: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<BranchLink>> {
        let found = parse_web(raw).map(|(repo, target)| {
            let mut link = BranchLink {
                repo,
                ..BranchLink::default()
            };
            match target {
                Target::PullRequest(number) => link.number = number,
                Target::WorkItem(number) => (link.number, link.issue) = (number, true),
                Target::Branch(branch) => link.tree_path = branch,
            }
            link
        });
        Box::pin(ready(found))
    }

    fn change_request_head<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestHead>> {
        Box::pin(self.client.head(call, repo, number))
    }

    /// The merge preview ref; Azure serves no head ref.
    fn change_request_ref(&self, number: i64) -> String {
        format!("refs/pull/{number}/merge")
    }
}

impl CliSetup for Azure {
    fn setup(&self) -> clisetup::Setup {
        setup()
    }

    /// Probes the default organization.
    fn cli_status<'a>(&'a self, call: &'a Ctx, refresh: bool) -> BoxFuture<'a, Status> {
        Box::pin(async move {
            if refresh {
                self.client.discovery.forget_defaults();
            }
            self.org_status(call, "").await
        })
    }
}
