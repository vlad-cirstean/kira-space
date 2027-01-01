//! The provider neutral contract of a repository's code host.

use futures_util::future::BoxFuture;
use kira_service::Ctx;
use kira_wire::{clisetup, githost};
use serde::{Deserialize, Deserializer};

use crate::links::Url;
use crate::{Answer, Status};

/// A `null` reads as the default, as Go decodes it.
pub(crate) fn null_default<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(from)?.unwrap_or_default())
}

/// One hosted repository; `owner` may be a nested group path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Repo {
    pub host: String,
    pub owner: String,
    pub name: String,
}

pub const MERGEABLE_YES: &str = "mergeable";
pub const MERGEABLE_CONFLICT: &str = "conflicting";

/// One pull or merge request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequest {
    pub number: i64,
    pub title: String,
    pub url: String,
    /// `open`, `draft`, `merged` or `closed`.
    pub state: String,
    pub head_ref: String,
    pub head_sha: String,
    /// Owns the repository `head_ref` lives in; empty when gone.
    pub head_owner: String,
    pub base_ref: String,
    /// Unix milliseconds.
    pub updated_at: i64,
    /// The host's opaque id for batched refreshes.
    pub node_id: String,
    pub draft: bool,
    /// Empty, `APPROVED`, `CHANGES_REQUESTED` or `REVIEW_REQUIRED`.
    pub review_decision: String,
    /// Empty, `SUCCESS`, `FAILURE`, `PENDING`, `ERROR` or `EXPECTED`.
    pub checks_state: String,
    /// [`MERGEABLE_YES`], [`MERGEABLE_CONFLICT`] or empty.
    pub mergeable: String,
    pub auto_merge: bool,
    /// The host's totals; `None` when the host does not say.
    pub comments: Option<i64>,
    pub reviews: Option<i64>,
}

/// A provider's display text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    pub label: &'static str,
    pub change_request: &'static str,
    pub change_request_noun: &'static str,
    pub change_request_short: &'static str,
    pub cli: &'static str,
}

pub const LINK_CHANGE_REQUEST: &str = "changeRequest";
pub const LINK_ISSUE: &str = "issue";

pub const REVIEW_APPROVE: &str = "approve";
pub const REVIEW_COMMENT: &str = "comment";
pub const REVIEW_REQUEST_CHANGES: &str = "requestChanges";

/// Bounds a comment body; GitHub caps one at 65,536 characters.
pub const MAX_HOST_COMMENT_BYTES: usize = 64 << 10;

/// One submitted review.
#[derive(Clone, Debug, Default)]
pub struct Review {
    pub event: String,
    /// Empty only for [`REVIEW_APPROVE`].
    pub body: String,
    /// The head it applies to.
    pub commit_sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewTarget {
    pub title: String,
    pub state: String,
    pub head_sha: String,
    /// Host login; empty when none.
    pub author: String,
}

/// A new comment on lines of one file at a change request's head.
#[derive(Clone, Debug, Default)]
pub struct LineComment {
    /// Relative to the repository, forward slashes.
    pub path: String,
    pub start: i64,
    pub end: i64,
    pub end_column: i64,
    pub commit_sha: String,
    pub body: String,
}

/// A pasted change request or branch link: `number > 0` names a change request, else `tree_path`
/// follows the branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchLink {
    pub repo: Repo,
    pub number: i64,
    pub tree_path: String,
    pub issue: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequestHead {
    pub request: ChangeRequest,
    /// Host login; empty when deleted.
    pub author: String,
}

/// What a provider knows of one issue or change request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkDetail {
    pub url: String,
    pub title: String,
    pub change_request: bool,
}

/// The host's remaining call budget; zero means unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RateLimit {
    pub remaining: i64,
    pub reset_at: Option<jiff::Timestamp>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeRequestPage {
    pub items: Vec<ChangeRequest>,
    pub end_cursor: String,
    pub has_next: bool,
    pub rate_limit: RateLimit,
}

/// One code host.
pub trait Provider: Send + Sync {
    /// The setting value.
    fn id(&self) -> &'static str;
    fn terms(&self) -> &'static Terms;

    fn parse_remote(&self, url: &str) -> Option<Repo>;
    /// Whether the repository's host belongs to this provider.
    fn claims<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, bool>;

    /// Whether the CLI can act on `repo`: installed and signed in.
    fn status<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, Status>;
    /// The signed in login for the repository's scope; empty when unknown.
    fn account<'a>(&'a self, call: &'a Ctx, repo: &'a Repo) -> BoxFuture<'a, String>;

    fn for_commit<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        sha: &'a str,
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>>;
    /// Includes closed ones, newest first.
    fn for_branch<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        branch: &'a str,
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>>;
    fn open<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>>;

    fn change_request_url(&self, repo: &Repo, number: i64) -> String;
    fn repo_url(&self, repo: &Repo) -> String;
    fn branch_url(&self, repo: &Repo, branch: &str) -> String;
    /// Checks a composed URL again before the browser opens it.
    fn is_change_request_url<'a>(&'a self, call: &'a Ctx, url: &'a Url<'a>) -> BoxFuture<'a, bool>;
    /// Reads an issue or change request link offline.
    fn parse_link(&self, raw: &str) -> Option<githost::Link>;

    // Roles a host may lack.
    fn sync(&self) -> Option<&dyn ChangeRequestSync> {
        None
    }
    fn reviews(&self) -> Option<&dyn Reviews> {
        None
    }
    fn line_comments(&self) -> Option<&dyn LineComments> {
        None
    }
    fn links(&self) -> Option<&dyn ChangeRequestLinks> {
        None
    }
    fn branch_links(&self) -> Option<&dyn BranchLinks> {
        None
    }
    fn link_details(&self) -> Option<&dyn LinkDetails> {
        None
    }
    fn link_forms(&self) -> Option<&dyn LinkForms> {
        None
    }
    fn cli(&self) -> Option<&dyn CliSetup> {
        None
    }
}

/// Pages change requests by recency, probes cheaply for change, and refreshes review and checks in
/// batches.
pub trait ChangeRequestSync: Send + Sync {
    /// Closed ones included, newest update first, after `cursor`.
    fn page<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        cursor: &'a str,
        first: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestPage>>;
    /// Whether anything changed since `etag`, and the new one.
    fn probe<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        etag: &'a str,
    ) -> BoxFuture<'a, Answer<(bool, String)>>;
    /// Review and checks state of `node_ids`; one not answered no longer exists or is invisible.
    fn checks<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        node_ids: &'a [String],
    ) -> BoxFuture<'a, Answer<Vec<ChangeRequest>>>;
}

/// Reviews and comments on change requests.
pub trait Reviews: Send + Sync {
    fn review_target<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ReviewTarget>>;
    fn submit_review<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        review: &'a Review,
    ) -> BoxFuture<'a, Answer<()>>;
    fn comment<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        body: &'a str,
    ) -> BoxFuture<'a, Answer<()>>;
}

/// Comments on file lines of a change request, right side.
pub trait LineComments: Send + Sync {
    fn comment_on_lines<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
        comment: &'a LineComment,
    ) -> BoxFuture<'a, Answer<()>>;
}

/// Resolves a pasted link to a branch.
pub trait BranchLinks: Send + Sync {
    fn parse_branch_link<'a>(
        &'a self,
        call: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<BranchLink>>;
    fn change_request_head<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<ChangeRequestHead>>;
    /// The ref the base repository serves a change request's head at.
    fn change_request_ref(&self, number: i64) -> String;
}

/// Reads an issue or change request's title and kind.
pub trait LinkDetails: Send + Sync {
    fn link_detail<'a>(
        &'a self,
        call: &'a Ctx,
        repo: &'a Repo,
        number: i64,
    ) -> BoxFuture<'a, Answer<LinkDetail>>;
}

/// Recognises a change request link; tabs, query and fragment are ignored.
pub trait ChangeRequestLinks: Send + Sync {
    fn parse_change_request_link<'a>(
        &'a self,
        call: &'a Ctx,
        raw: &'a str,
    ) -> BoxFuture<'a, Option<(Repo, i64)>>;
}

/// Rewrites a provider's shorthand and alternate spellings of a link to canonical https.
pub trait LinkForms: Send + Sync {
    fn expand_link(&self, text: &str) -> Option<String>;
}

/// A provider driven by a local CLI that Settings explains how to install.
pub trait CliSetup: Send + Sync {
    fn setup(&self) -> clisetup::Setup;
    /// Probes the primary account scope; `refresh` drops the cached probe.
    fn cli_status<'a>(&'a self, call: &'a Ctx, refresh: bool) -> BoxFuture<'a, Status>;
}
