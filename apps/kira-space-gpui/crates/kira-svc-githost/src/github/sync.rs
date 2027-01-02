//! The GraphQL page walk, the batched refresh and the conditional probe.

use std::collections::HashMap;
use std::time::Duration;

use jiff::Timestamp;
use kira_service::Ctx;
use serde::Deserialize;

use super::client::{API_TIMEOUT, Client, GraphqlFailure, Var, argv, repo_path};
use super::errors::{self, REASON_RATE_LIMITED};
use super::pr::unix_millis;
use super::runner::RunOutput;
use crate::{
    Answer, ChangeRequest, ChangeRequestPage, Kind, MERGEABLE_CONFLICT, MERGEABLE_YES, RateLimit,
    Repo, Status,
};

/// GitHub allows at most 100 a page.
const PAGE_SIZE: i64 = 100;
const CHECKS_BATCH: usize = 50;

macro_rules! pr_fields {
    () => {
        "id number title url state isDraft reviewDecision latestOpinionatedReviews(first:50,writersOnly:true){nodes{state}} mergeable autoMergeRequest{enabledAt} comments{totalCount} reviews{totalCount} updatedAt headRefName headRefOid baseRefName headRepositoryOwner{login} commits(last:1){nodes{commit{statusCheckRollup{state}}}}"
    };
}

pub(super) const PAGE_QUERY: &str = concat!(
    "query($owner:String!,$name:String!,$first:Int!,$after:String){repository(owner:$owner,name:$name){pullRequests(states:[OPEN,CLOSED,MERGED],orderBy:{field:UPDATED_AT,direction:DESC},first:$first,after:$after){pageInfo{endCursor hasNextPage} nodes{",
    pr_fields!(),
    "}}} rateLimit{remaining resetAt cost}}"
);

pub(super) const CHECKS_QUERY: &str = concat!(
    "query($ids:[ID!]!){nodes(ids:$ids){... on PullRequest{",
    pr_fields!(),
    "}} rateLimit{remaining resetAt cost}}"
);

#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Nodes<T> {
    // A partial answer nulls what could not be read: the list or one of its items.
    #[serde(default = "Vec::new", deserialize_with = "crate::null_default")]
    nodes: Vec<Option<T>>,
}

#[derive(Deserialize)]
struct Count {
    #[serde(rename = "totalCount", default)]
    total: i64,
}

#[derive(Deserialize)]
struct State {
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
struct CommitNode {
    commit: Commit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    status_check_rollup: Option<State>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct GqlPr {
    id: String,
    number: i64,
    title: String,
    url: String,
    state: String,
    is_draft: bool,
    review_decision: Option<String>,
    latest_opinionated_reviews: Option<Nodes<State>>,
    mergeable: Option<String>,
    updated_at: String,
    head_ref_name: String,
    head_ref_oid: String,
    base_ref_name: String,
    auto_merge_request: Option<serde::de::IgnoredAny>,
    head_repository_owner: Option<Login>,
    comments: Option<Count>,
    reviews: Option<Count>,
    commits: Option<Nodes<CommitNode>>,
}

impl GqlPr {
    /// GitHub's `reviewDecision`, empty where the base branch asks for no review: then each
    /// writer's latest opinion decides, requested changes first, as on the other hosts.
    fn decision(&self) -> String {
        if let Some(decision) = self.review_decision.as_deref().filter(|d| !d.is_empty()) {
            return decision.to_owned();
        }
        let states = self
            .latest_opinionated_reviews
            .iter()
            .flat_map(|r| r.nodes.iter().flatten());
        let mut approved = String::new();
        for review in states {
            match review.state.as_str() {
                "CHANGES_REQUESTED" => return review.state.clone(),
                "APPROVED" => approved.clone_from(&review.state),
                _ => {}
            }
        }
        approved
    }

    fn change_request(self) -> ChangeRequest {
        let decision = self.decision();
        let mut out = ChangeRequest {
            number: self.number,
            title: self.title,
            url: self.url,
            head_ref: self.head_ref_name,
            head_sha: self.head_ref_oid,
            head_owner: self
                .head_repository_owner
                .map_or_else(String::new, |o| o.login),
            base_ref: self.base_ref_name,
            updated_at: unix_millis(&self.updated_at),
            node_id: self.id,
            review_decision: decision,
            comments: self.comments.map(|c| c.total),
            reviews: self.reviews.map(|c| c.total),
            ..ChangeRequest::default()
        };
        match self.state.as_str() {
            "MERGED" => out.state = "merged".into(),
            "OPEN" => {
                out.draft = self.is_draft;
                out.state = if self.is_draft { "draft" } else { "open" }.into();
                out.checks_state = self
                    .commits
                    .and_then(|c| c.nodes.into_iter().flatten().next())
                    .and_then(|n| n.commit.status_check_rollup)
                    .map_or_else(String::new, |r| r.state);
                out.mergeable = match self.mergeable.as_deref() {
                    Some("MERGEABLE") => MERGEABLE_YES,
                    Some("CONFLICTING") => MERGEABLE_CONFLICT,
                    _ => "",
                }
                .into();
                out.auto_merge = self.auto_merge_request.is_some();
            }
            _ => out.state = "closed".into(),
        }
        out
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct GqlRateLimit {
    remaining: i64,
    reset_at: String,
}

impl GqlRateLimit {
    fn parse(&self) -> RateLimit {
        RateLimit {
            remaining: self.remaining,
            reset_at: self.reset_at.parse().ok(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    end_cursor: Option<String>,
    has_next_page: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pulls {
    page_info: PageInfo,
    #[serde(default, deserialize_with = "crate::null_default")]
    nodes: Vec<Option<GqlPr>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_requests: Pulls,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageData {
    repository: Option<Repository>,
    #[serde(default, deserialize_with = "crate::null_default")]
    rate_limit: GqlRateLimit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChecksData {
    #[serde(default, deserialize_with = "crate::null_default")]
    nodes: Vec<Option<GqlPr>>,
}

impl Client {
    /// One page of every pull request, newest update first, closed and merged included.
    pub(super) async fn pulls_page(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        cursor: &str,
        first: i64,
    ) -> Answer<ChangeRequestPage> {
        let first = if (1..=PAGE_SIZE).contains(&first) {
            first
        } else {
            PAGE_SIZE
        };
        let mut vars = vec![
            Var::Str("owner", &repo.owner),
            Var::Str("name", &repo.name),
            Var::Int("first", first),
        ];
        if !cursor.is_empty() {
            vars.push(Var::Str("after", cursor));
        }
        let data: PageData = self
            .graphql(ctx, &repo.host, PAGE_QUERY, &vars)
            .await
            .map_err(|GraphqlFailure(status)| status)?;
        let Some(repository) = data.repository else {
            return Err(Box::new(errors::gone(&repo.host)));
        };
        let pulls = repository.pull_requests;
        Ok(ChangeRequestPage {
            items: pulls
                .nodes
                .into_iter()
                .flatten()
                .map(GqlPr::change_request)
                .collect(),
            end_cursor: pulls.page_info.end_cursor.unwrap_or_default(),
            has_next: pulls.page_info.has_next_page,
            rate_limit: data.rate_limit.parse(),
        })
    }

    /// The current state of the pull requests with `ids`, in batches; one GitHub no longer shows
    /// is absent.
    pub(super) async fn pulls_by_node_id(
        &self,
        ctx: &Ctx,
        repo: &Repo,
        ids: &[String],
    ) -> Answer<Vec<ChangeRequest>> {
        let mut found = Vec::new();
        for chunk in ids.chunks(CHECKS_BATCH) {
            let vars: Vec<Var<'_>> = chunk.iter().map(|id| Var::Str("ids[]", id)).collect();
            let data: ChecksData = self
                .graphql(ctx, &repo.host, CHECKS_QUERY, &vars)
                .await
                .map_err(|GraphqlFailure(status)| status)?;
            found.extend(
                data.nodes
                    .into_iter()
                    .flatten()
                    .filter(|n| !n.id.is_empty())
                    .map(GqlPr::change_request),
            );
        }
        Ok(found)
    }

    /// Whether the newest updated listing changed since `etag`; a 304 costs no rate limit.
    pub(super) async fn probe(&self, ctx: &Ctx, repo: &Repo, etag: &str) -> Answer<(bool, String)> {
        let path = format!(
            "repos/{}/pulls?state=all&sort=updated&direction=desc&per_page=1",
            repo_path(repo)
        );
        let args = probe_argv(&repo.host, &path, etag);
        let run = self.spawn(ctx, &repo.host, args, API_TIMEOUT).await?;
        match run {
            Ok(out) if !ctx.is_cancelled() => {
                parse_probe(&repo.host, &out, etag, ctx.clock().now().timestamp())
            }
            run => Err(Box::new(errors::classify(
                &repo.host,
                run.as_ref(),
                ctx.is_cancelled(),
            ))),
        }
    }
}

fn probe_argv(host: &str, path: &str, etag: &str) -> Vec<String> {
    let mut args = argv(host, "GET", path);
    let path = args.pop();
    args.push("-i".into());
    if !etag.is_empty() {
        args.extend(["-H".into(), format!("If-None-Match: {etag}")]);
    }
    args.extend(path);
    args
}

/// `gh` exits non-zero on a 304, so the HTTP status line decides.
fn parse_probe(
    host: &str,
    out: &RunOutput,
    sent_etag: &str,
    now: Timestamp,
) -> Answer<(bool, String)> {
    let header = parse_header_block(&out.stdout);
    match &header {
        Some((304, _)) => return Ok((false, sent_etag.to_owned())),
        Some((200..300, headers)) => {
            let etag = headers.get("etag").cloned().unwrap_or_default();
            return Ok((true, etag));
        }
        Some((403 | 429, headers)) if rate_limit_headers(headers) => {
            let mut status = Status::new(Kind::Forbidden, host, REASON_RATE_LIMITED);
            status.rate_limited = true;
            status.reset_at = header_reset_at(headers, now);
            return Err(Box::new(status));
        }
        _ => {}
    }
    let status = errors::classify(host, Ok(out), false);
    if status.ok() {
        Ok((false, String::new()))
    } else {
        Err(Box::new(status))
    }
}

/// The status code and lower case headers of `gh api -i`. Read by hand: `gh` prints `HTTP/2.0`,
/// which HTTP/1 parsers refuse.
fn parse_header_block(stdout: &[u8]) -> Option<(u16, HashMap<String, String>)> {
    let text = String::from_utf8_lossy(stdout).replace("\r\n", "\n");
    let mut lines = text.split("\n\n").next()?.split('\n');
    let first = lines.next()?;
    if !first.starts_with("HTTP/") {
        return None;
    }
    let code = first.split_whitespace().nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_lowercase(), value.trim().to_owned()))
        .collect();
    Some((code, headers))
}

fn rate_limit_headers(headers: &HashMap<String, String>) -> bool {
    headers
        .get("x-ratelimit-remaining")
        .is_some_and(|v| v == "0")
        || headers.get("retry-after").is_some_and(|v| !v.is_empty())
}

/// `retry-after` (seconds) wins over `x-ratelimit-reset` (Unix seconds).
fn header_reset_at(headers: &HashMap<String, String>, now: Timestamp) -> Option<Timestamp> {
    let number = |name: &str| headers.get(name)?.parse::<i64>().ok();
    if let Some(seconds) = number("retry-after").and_then(|s| u64::try_from(s).ok()) {
        return now.checked_add(Duration::from_secs(seconds)).ok();
    }
    number("x-ratelimit-reset")
        .filter(|&s| s > 0)
        .and_then(|s| Timestamp::from_second(s).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(file: &str) -> RunOutput {
        let path = format!("{}/testdata/{file}", env!("CARGO_MANIFEST_DIR"));
        RunOutput {
            stdout: std::fs::read(path).expect("a testdata file"),
            exit_code: 1,
            ..RunOutput::default()
        }
    }

    #[test]
    fn the_probe_reads_the_status_line() {
        let now = Timestamp::from_second(1_000).expect("a time");
        let (changed, etag) =
            parse_probe("h", &answer("probe_304.txt"), "old", now).expect("ok on 304");
        assert_eq!((changed, etag.as_str()), (false, "old"));
        let (changed, etag) =
            parse_probe("h", &answer("probe_200.txt"), "old", now).expect("ok on 200");
        assert!(changed);
        assert!(!etag.is_empty() && etag != "old");
        assert_eq!(etag, "W/\"9b2e77\"");
        let limited = parse_probe("h", &answer("probe_403.txt"), "", now).expect_err("a limit");
        assert!(limited.rate_limited);
        assert_eq!(
            limited.reset_at.map(Timestamp::as_second),
            Some(1_793_008_800)
        );
        let bare = RunOutput {
            exit_code: 1,
            stderr: b"gh: Bad credentials (HTTP 401)".to_vec(),
            ..RunOutput::default()
        };
        let refused = parse_probe("h", &bare, "", now).expect_err("no header block");
        assert_eq!(refused.kind, Kind::Unauthenticated);
    }

    /// GitHub refuses a whole request over an invalid document, which the fixtures never see.
    #[test]
    fn the_documents_validate_against_githubs_schema() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/github-schema.docs.graphql"
        );
        let source = std::fs::read_to_string(path).expect("the schema");
        let schema = apollo_compiler::Schema::parse_and_validate(source, "schema.graphql")
            .expect("a valid schema");
        for document in [PAGE_QUERY, CHECKS_QUERY] {
            let parsed = apollo_compiler::ExecutableDocument::parse_and_validate(
                &schema,
                document,
                "query.graphql",
            );
            parsed.expect("a valid document");
        }
    }

    #[test]
    fn the_conditional_header_comes_before_the_path() {
        let args = probe_argv("h", "repos/o/r/pulls", "W/\"1\"");
        assert_eq!(
            args[args.len() - 4..],
            ["-i", "-H", "If-None-Match: W/\"1\"", "repos/o/r/pulls"]
        );
        assert_eq!(
            probe_argv("h", "p", "").last().map(String::as_str),
            Some("p")
        );
    }
}
