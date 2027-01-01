//! Azure's pull request shapes to the neutral one.

use serde::Deserialize;

use super::links::repo_web_url;
use super::remote::split;
use crate::{ChangeRequest, MERGEABLE_CONFLICT, MERGEABLE_YES, Repo};

const PR_BASE_FIELDS: &str = "id:pullRequestId,title:title,status:status,draft:isDraft,src:sourceRefName,dst:targetRefName,head:lastMergeSourceCommit.commitId,created:creationDate,closed:closedDate,author:createdBy.uniqueName,forkRepo:forkSource.repository.name,forkProject:forkSource.repository.project.name,mergeStatus:mergeStatus,autoComplete:autoCompleteSetBy.uniqueName";

/// Projections keep the output under the 1 MiB read limit.
fn pr_fields() -> String {
    format!("{PR_BASE_FIELDS},reviewers:reviewers[].{{vote:vote,required:isRequired}}")
}

pub(super) fn list_query() -> String {
    format!("[].{{{}}}", pr_fields())
}

pub(super) fn show_query() -> String {
    format!("{{{}}}", pr_fields())
}

pub(super) const POLICY_QUERY: &str = "[].{status:status,type:configuration.type.displayName}";

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct RawReviewer {
    vote: i64,
    required: Option<bool>,
}

/// One pull request from the projection above.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct RawPr {
    pub(super) id: i64,
    title: Option<String>,
    status: Option<String>,
    draft: Option<bool>,
    src: Option<String>,
    dst: Option<String>,
    head: Option<String>,
    created: Option<String>,
    pub(super) author: Option<String>,
    #[serde(rename = "forkRepo")]
    fork_repo: Option<String>,
    #[serde(rename = "forkProject")]
    fork_project: Option<String>,
    reviewers: Option<Vec<RawReviewer>>,
    #[serde(rename = "mergeStatus")]
    merge_status: Option<String>,
    /// Who set auto-complete.
    #[serde(rename = "autoComplete")]
    auto_complete: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Commit {
    #[serde(rename = "commitId")]
    id: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Identity {
    unique_name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RestReviewer {
    vote: i64,
    is_required: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Named {
    name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ForkRepository {
    name: Option<String>,
    project: Option<Named>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Fork {
    repository: Option<ForkRepository>,
}

/// A pull request as REST prints it, for `az devops invoke`.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct RestPr {
    pub(super) pull_request_id: i64,
    title: Option<String>,
    status: Option<String>,
    is_draft: Option<bool>,
    source_ref_name: Option<String>,
    target_ref_name: Option<String>,
    creation_date: Option<String>,
    last_merge_source_commit: Option<Commit>,
    created_by: Option<Identity>,
    reviewers: Option<Vec<RestReviewer>>,
    merge_status: Option<String>,
    auto_complete_set_by: Option<Identity>,
    fork_source: Option<Fork>,
}

impl From<RestPr> for RawPr {
    fn from(p: RestPr) -> Self {
        let fork = p.fork_source.and_then(|f| f.repository);
        let (fork_repo, fork_project) =
            fork.map_or((None, None), |r| (r.name, r.project.and_then(|p| p.name)));
        Self {
            id: p.pull_request_id,
            title: p.title,
            status: p.status,
            draft: p.is_draft,
            src: p.source_ref_name,
            dst: p.target_ref_name,
            head: p.last_merge_source_commit.and_then(|c| c.id),
            created: p.creation_date,
            author: p.created_by.and_then(|i| i.unique_name),
            fork_repo,
            fork_project,
            reviewers: p.reviewers.map(|all| {
                all.into_iter()
                    .map(|r| RawReviewer {
                        vote: r.vote,
                        required: r.is_required,
                    })
                    .collect()
            }),
            merge_status: p.merge_status,
            auto_complete: p.auto_complete_set_by.and_then(|i| i.unique_name),
        }
    }
}

/// One policy evaluation.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct RawPolicy {
    status: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

fn branch(name: Option<String>) -> String {
    let name = name.unwrap_or_default();
    name.strip_prefix("refs/heads/")
        .map_or_else(|| name.clone(), str::to_owned)
}

/// Azure keeps no update time, so `updated_at` is the creation time.
pub(super) fn change_request(repo: &Repo, p: RawPr) -> ChangeRequest {
    let head_owner = match p.fork_repo.as_deref().filter(|r| !r.is_empty()) {
        Some(fork) => {
            let org = split(repo).map_or("", |(org, _)| org);
            let project = p.fork_project.as_deref().unwrap_or_default();
            format!("{org}/{project}/{fork}")
        }
        None => repo.owner.clone(),
    };
    let mut out = ChangeRequest {
        number: p.id,
        review_decision: review_decision(p.reviewers.as_deref().unwrap_or_default()).into(),
        title: p.title.unwrap_or_default(),
        head_ref: branch(p.src),
        head_sha: p.head.unwrap_or_default(),
        head_owner,
        base_ref: branch(p.dst),
        updated_at: p
            .created
            .and_then(|at| at.parse::<jiff::Timestamp>().ok())
            .map_or(0, jiff::Timestamp::as_millisecond),
        node_id: p.id.to_string(),
        url: format!("{}/pullrequest/{}", repo_web_url(repo), p.id),
        ..ChangeRequest::default()
    };
    match p.status.as_deref() {
        Some("completed") => out.state = "merged".into(),
        Some("abandoned") => out.state = "closed".into(),
        _ => {
            out.draft = p.draft.unwrap_or_default();
            out.state = if out.draft { "draft" } else { "open" }.into();
            out.mergeable = match p.merge_status.as_deref() {
                Some("succeeded") => MERGEABLE_YES,
                Some("conflicts") => MERGEABLE_CONFLICT,
                _ => "",
            }
            .into();
            out.auto_merge = p.auto_complete.is_some_and(|who| !who.is_empty());
        }
    }
    out
}

/// A rejection or wait for the author wins, then an unvoted required reviewer, then an approval.
fn review_decision(reviewers: &[RawReviewer]) -> &'static str {
    if reviewers.iter().any(|r| r.vote <= -5) {
        "CHANGES_REQUESTED"
    } else if reviewers
        .iter()
        .any(|r| r.required == Some(true) && r.vote == 0)
    {
        "REVIEW_REQUIRED"
    } else if reviewers.iter().any(|r| r.vote >= 5) {
        "APPROVED"
    } else {
        ""
    }
}

/// Rolls up the Build and Status policy evaluations only.
pub(super) fn checks_state(evaluations: &[RawPolicy]) -> &'static str {
    let found: Vec<&str> = evaluations
        .iter()
        .filter(|e| matches!(e.kind.as_deref(), Some("Build" | "Status")))
        .filter_map(|e| e.status.as_deref())
        .collect();
    let has = |wanted: &[&str]| found.iter().any(|s| wanted.contains(s));
    if has(&["rejected"]) {
        "FAILURE"
    } else if has(&["broken"]) {
        "ERROR"
    } else if has(&["queued", "running"]) {
        "PENDING"
    } else if has(&["approved"]) {
        "SUCCESS"
    } else {
        ""
    }
}
