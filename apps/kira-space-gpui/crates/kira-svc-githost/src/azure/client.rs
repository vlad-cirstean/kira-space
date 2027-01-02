//! Every `az` call behind the sign-in gate.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use crate::cli::Cli;
use futures_util::stream::{self, StreamExt};
use kira_files::Service as Files;
use kira_service::Ctx;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::discovery::{Discovery, argv};
use super::errors::{REASON_UNREADABLE, classify, status};
use super::map::{self, POLICY_QUERY, RawPolicy, RawPr, RestPr};
use super::remote::{HOST, org_url, split};
use super::runner::{Runner, run_within};
use crate::{Answer, ChangeRequest, ChangeRequestHead, Kind, Repo, Status};

const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const API_VERSION: &str = "7.1";
/// `az`'s own `--top` cap.
pub(super) const LIST_PAGE: i64 = 100;
/// Bounds `open` like GitHub's 300 rows.
const MAX_OPEN_PAGES: i64 = 3;
/// Bounds `for_commit` like GitHub's `per_page=10`.
const MAX_COMMIT_PRS: usize = 10;
/// Concurrent `az repos pr policy list` starts.
const CHECK_WORKERS: usize = 4;

/// The organization and project of a call.
pub(super) struct Site<'a> {
    pub(super) org: String,
    pub(super) project: &'a str,
}

pub(super) fn site(repo: &Repo) -> Answer<Site<'_>> {
    let Some((org, project)) = split(repo) else {
        let reason = format!(
            "not an Azure Repos repository: {}/{}",
            repo.owner, repo.name
        );
        return Err(Box::new(Status::new(Kind::Forbidden, HOST, reason)));
    };
    Ok(Site {
        org: org_url(org),
        project,
    })
}

fn decode<T: DeserializeOwned>(org: &str, out: &[u8]) -> Answer<T> {
    serde_json::from_slice(out)
        .map_err(|_| Box::new(status(org, Kind::Forbidden, REASON_UNREADABLE)))
}

/// A REST resource of the git area.
struct Rest<'a> {
    resource: &'a str,
    route: Vec<String>,
    body: Value,
    write: bool,
}

pub(super) type Client = Cli<Discovery, dyn Runner>;

impl Client {
    /// One command for `org`; `write` marks one that may take effect without an answer.
    pub(super) async fn call(
        &self,
        ctx: &Ctx,
        org: &str,
        write: bool,
        args: &[String],
    ) -> Answer<Vec<u8>> {
        let (_child, cancel) = ctx.cancellable();
        let signed_in = self.discovery.status(&cancel, org).await;
        if !signed_in.ok() {
            return Err(Box::new(signed_in));
        }
        let path = Path::new(&signed_in.path);
        run_within(self.runner.as_ref(), &cancel, path, CALL_TIMEOUT, args)
            .await
            .map_err(|failed| Box::new(classify(org, &failed, write)))
    }

    async fn call_json<T: DeserializeOwned>(
        &self,
        ctx: &Ctx,
        org: &str,
        args: &[String],
    ) -> Answer<T> {
        let out = self.call(ctx, org, false, args).await?;
        decode(org, &out)
    }

    pub(super) async fn pr_list(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        extra: &[&str],
    ) -> Answer<Vec<RawPr>> {
        let site = site(repo)?;
        let query = map::list_query();
        let mut all = vec![
            "--project",
            site.project,
            "--repository",
            &repo.name,
            "--query",
            &query,
        ];
        all.extend_from_slice(extra);
        let args = argv(&["repos", "pr", "list"], &site.org, &all);
        self.call_json(ctx, &site.org, &args).await
    }

    pub(super) async fn for_branch(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        branch: &str,
    ) -> Answer<Vec<ChangeRequest>> {
        // `az` reads the file an argument starting with `@` names, and anyone who pushes a
        // branch picks its name. A value after `=` is safe once it does not start with `@`.
        let source = format!("--source-branch=refs/heads/{branch}");
        let extra = [&*source, "--status", "all", "--top", "5"];
        let raw = self.pr_list(ctx, repo, &extra).await?;
        let mut found: Vec<ChangeRequest> = raw
            .into_iter()
            .map(|p| map::change_request(repo, p))
            // A fork's pull requests are not this repository's branches.
            .filter(|c| c.head_owner == repo.owner)
            .collect();
        found.sort_by_key(|c| std::cmp::Reverse(c.number));
        Ok(found)
    }

    /// The active snapshot, at most [`MAX_OPEN_PAGES`] pages.
    async fn active(&self, ctx: &Ctx, repo: &Repo) -> Answer<Vec<RawPr>> {
        let mut all = Vec::new();
        for page in 0..MAX_OPEN_PAGES {
            let (top, skip) = (LIST_PAGE.to_string(), (page * LIST_PAGE).to_string());
            let extra = ["--status", "active", "--top", &top, "--skip", &skip];
            let raw = self.pr_list(ctx, repo, &extra).await?;
            let short = (raw.len() as i64) < LIST_PAGE;
            all.extend(raw);
            if short {
                break;
            }
        }
        Ok(all)
    }

    pub(super) async fn open(&self, ctx: &Ctx, repo: &Repo) -> Answer<Vec<ChangeRequest>> {
        let raw = self.active(ctx, repo).await?;
        Ok(raw
            .into_iter()
            .map(|p| map::change_request(repo, p))
            .collect())
    }

    /// Pull requests holding `sha` as source or merge commit, through a REST resource as `az` has
    /// no command.
    pub(super) async fn for_commit(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        sha: &str,
    ) -> Answer<Vec<ChangeRequest>> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Found {
            results: Vec<std::collections::BTreeMap<String, Vec<RestPr>>>,
        }
        let site = site(repo)?;
        let rest = Rest {
            resource: "pullRequestQuery",
            route: vec![
                format!("project={}", site.project),
                format!("repositoryId={}", repo.name),
            ],
            body: json!({"queries": [
                {"type": "commit", "items": [sha]},
                {"type": "lastMergeCommit", "items": [sha]},
            ]}),
            write: false,
        };
        let out = self.invoke(ctx, &site.org, rest).await?;
        let found: Found = decode(&site.org, &out)?;
        let mut seen = HashSet::new();
        let mut requests: Vec<ChangeRequest> = found
            .results
            .into_iter()
            .flat_map(|by_commit| by_commit.into_values().flatten())
            .filter(|p| seen.insert(p.pull_request_id))
            .map(|p| map::change_request(repo, p.into()))
            .collect();
        requests.sort_by_key(|c| std::cmp::Reverse(c.number));
        requests.truncate(MAX_COMMIT_PRS);
        Ok(requests)
    }

    /// `az devops invoke`; the body goes in a private temporary file.
    async fn invoke(&self, ctx: &Ctx, org: &str, rest: Rest<'_>) -> Answer<Vec<u8>> {
        let mut body = rest.body.to_string().into_bytes();
        body.push(b'\n');
        let unwritten = |why: String| {
            let reason = format!("could not write the request body: {why}");
            Box::new(status(org, Kind::Forbidden, reason))
        };
        let file = ctx
            .blocking(move || Files::host().temp_file(None, "kira-az-*.json", &body))
            .await
            .map_err(|e| unwritten(e.message))?
            .map_err(|e| unwritten(e.to_string()))?;
        let path = file.path().to_string_lossy().into_owned();
        let mut extra = vec![
            "--area",
            "git",
            "--resource",
            rest.resource,
            "--route-parameters",
        ];
        extra.extend(rest.route.iter().map(String::as_str));
        extra.extend(["--http-method", "POST", "--in-file", &path]);
        extra.extend(["--api-version", API_VERSION]);
        let args = argv(&["devops", "invoke"], org, &extra);
        self.call(ctx, org, rest.write, &args).await
    }

    /// A thread on a pull request.
    pub(super) async fn post_thread(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
        thread: Value,
    ) -> Answer<()> {
        let site = site(repo)?;
        let rest = Rest {
            resource: "pullRequestThreads",
            route: vec![
                format!("project={}", site.project),
                format!("repositoryId={}", repo.name),
                format!("pullRequestId={number}"),
            ],
            body: thread,
            write: true,
        };
        self.invoke(ctx, &site.org, rest).await.map(drop)
    }

    pub(super) async fn pr_show(&self, ctx: &Ctx, repo: &Repo, number: i64) -> Answer<RawPr> {
        let site = site(repo)?;
        let (id, query) = (number.to_string(), map::show_query());
        let extra = ["--id", &id, "--query", &query];
        let args = argv(&["repos", "pr", "show"], &site.org, &extra);
        self.call_json(ctx, &site.org, &args).await
    }

    pub(super) async fn head(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        number: i64,
    ) -> Answer<ChangeRequestHead> {
        let raw = self.pr_show(ctx, repo, number).await?;
        let author = raw.author.clone().unwrap_or_default();
        Ok(ChangeRequestHead {
            request: map::change_request(repo, raw),
            author,
        })
    }

    async fn policies(&self, ctx: &Ctx, org: &str, number: i64) -> Answer<Vec<RawPolicy>> {
        let id = number.to_string();
        let extra = ["--id", &id, "--query", POLICY_QUERY];
        let args = argv(&["repos", "pr", "policy", "list"], org, &extra);
        self.call_json(ctx, org, &args).await
    }

    /// One pull request of a refresh: an active one with its policy rollup, one that left active
    /// read by id, a gone one absent.
    async fn refreshed(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        org: &str,
        id: i64,
        active: Option<ChangeRequest>,
    ) -> Answer<Option<ChangeRequest>> {
        if let Some(mut request) = active {
            let evaluations = self.policies(ctx, org, id).await?;
            request.checks_state = map::checks_state(&evaluations).into();
            return Ok(Some(request));
        }
        match self.pr_show(ctx, repo, id).await {
            Ok(raw) => Ok(Some(map::change_request(repo, raw))),
            Err(status) if status.gone => Ok(None),
            Err(status) => Err(status),
        }
    }

    pub(super) async fn checks(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        ids: &[i64],
    ) -> Answer<Vec<ChangeRequest>> {
        let org = site(repo)?.org;
        let active = self.open(ctx, repo).await?;
        // Owned items: a closure over borrowed ids is not general enough for a boxed future.
        let wanted: Vec<_> = ids
            .iter()
            .map(|&id| (id, active.iter().find(|c| c.number == id).cloned()))
            .collect();
        let answers: Vec<Answer<Option<ChangeRequest>>> = stream::iter(
            wanted
                .into_iter()
                .map(|(id, found)| self.refreshed(ctx, repo, &org, id, found)),
        )
        .buffered(CHECK_WORKERS)
        .collect()
        .await;
        answers.into_iter().filter_map(Result::transpose).collect()
    }
}
