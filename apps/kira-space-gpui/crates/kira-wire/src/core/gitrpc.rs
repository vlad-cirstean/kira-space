use serde::{Deserialize, Serialize};

use crate::Json;
use crate::gitclient;
use crate::githost;
use crate::gitreview;
use crate::gitsession;
use crate::porcelain;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AppInitResult {
    #[serde(rename = "serverVersion")]
    pub server_version: String,
    pub git: gitclient::GitStatus,
    #[serde(rename = "dateFormat")]
    pub date_format: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoOpenParams {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoCloseParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoOpenResult {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<gitclient::RepoSummary>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<gitclient::GitStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CommitRangeParams {
    pub base: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SearchQueryParams {
    pub text: String,
    #[serde(rename = "caseSensitive")]
    pub case_sensitive: bool,
    #[serde(rename = "wholeWord")]
    pub whole_word: bool,
    pub regex: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SearchRunParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub query: SearchQueryParams,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SearchHit {
    pub sha: String,
    pub subject: String,
    #[serde(rename = "authorName")]
    pub author_name: String,
    #[serde(rename = "authorEmail")]
    pub author_email: String,
    #[serde(rename = "authorTime")]
    pub author_time: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SearchRunResult {
    pub kind: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub hits: Vec<SearchHit>,
    pub total: i64,
    pub truncated: bool,
    pub scanned: i64,
    pub complete: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GraphStatusParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<CommitRangeParams>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GraphStatusResult {
    pub loaded: i64,
    pub remaining: i64,
    pub exhausted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GraphLoadMoreParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<CommitRangeParams>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GraphLoadMoreResult {
    pub started: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GraphRefreshParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GraphRefreshResult {
    pub restarted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GraphReportFailureParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GraphStreamParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(rename = "resumeThroughRow", skip_serializing_if = "Option::is_none")]
    pub resume_through_row: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<CommitRangeParams>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CommitDetailParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub sha: String,
    #[serde(rename = "parentIndex", skip_serializing_if = "Option::is_none")]
    pub parent_index: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CommitFileDiffParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub sha: String,
    pub path: String,
    #[serde(rename = "originalPath", skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    #[serde(rename = "parentIndex", skip_serializing_if = "Option::is_none")]
    pub parent_index: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileReadParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub rev: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileGoToTargetParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub rev: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BlameLineParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub path: String,
    pub line: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rev: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WorkingDetailParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorkingDetailResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<porcelain::FileChange>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GraphChunk {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub seq: i64,
    pub from: i64,
    pub to: i64,
    pub source: String,
    pub remaining: i64,
    pub exhausted: bool,
    pub commits: Json,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RefsListParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StatusGetParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PreflightCheckoutParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub target: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpRunParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub op: gitsession::OpRequest,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StashListParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StashListResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub entries: Vec<porcelain::StashEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StashShowParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PreflightStashBranchParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub sha: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewResolveBaseParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemotePullPreflightParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemotePushPreflightParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub remote: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemoteRunParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub kind: String,
    pub remote: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(rename = "setUpstream", skip_serializing_if = "std::ops::Not::not")]
    pub set_upstream: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prune: bool,
    #[serde(rename = "pruneTags", skip_serializing_if = "std::ops::Not::not")]
    pub prune_tags: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub strategy: String,
    #[serde(rename = "rebaseMerges", skip_serializing_if = "std::ops::Not::not")]
    pub rebase_merges: bool,
    #[serde(rename = "expectedRemoteTip", skip_serializing_if = "Option::is_none")]
    pub expected_remote_tip: Option<String>,
    #[serde(rename = "plainForce", skip_serializing_if = "std::ops::Not::not")]
    pub plain_force: bool,
    #[serde(rename = "confirmToken", skip_serializing_if = "String::is_empty")]
    pub confirm_token: String,
    #[serde(rename = "remoteBranch", skip_serializing_if = "String::is_empty")]
    pub remote_branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemoteCancelParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RemoteCancelResult {
    pub cancelled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewFilesParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub base: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewRemovedListParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub base: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewRemovedDismissParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewRemovedDismissResult {
    pub dismissed: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewFileDiffParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub base: String,
    pub path: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewMarkParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub path: String,
    pub reviewed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranges: Option<Vec<gitreview::LineRange>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewMarkResult {
    pub review: gitsession::ReviewFileStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewMarkManyParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
    pub reviewed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewMarkManyEntry {
    pub path: String,
    pub review: gitsession::ReviewFileStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewMarkManyResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub results: Vec<ReviewMarkManyEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewSnapshotParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentAddParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub path: String,
    pub at: String,
    pub range: gitreview::LineRange,
    pub body: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentSetStateParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub id: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentSetStateResult {
    pub changed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentReplyParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub id: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentReplyResult {
    pub comment: gitsession::CommentEntry,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentEditParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub id: String,
    pub body: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentEditResult {
    pub changed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentAddResult {
    pub comment: gitsession::CommentEntry,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentListParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentRemoveParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentRemoveResult {
    pub removed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentClearParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentClearResult {
    pub removed: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewCommentExportParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewCommentExportResult {
    pub at: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoSettingsSnapshot {
    #[serde(rename = "kiraSpace.graph.pageSize")]
    pub kira_space_graph_page_size: i64,
    #[serde(rename = "kiraSpace.graph.scope")]
    pub kira_space_graph_scope: String,
    #[serde(rename = "kiraSpace.stash.showInGraph")]
    pub kira_space_stash_show_in_graph: bool,
    #[serde(rename = "kiraSpace.stash.includeUntracked")]
    pub kira_space_stash_include_untracked: bool,
    #[serde(
        rename = "kiraSpace.review.baseCandidates",
        deserialize_with = "crate::null_default"
    )]
    pub kira_space_review_base_candidates: Vec<String>,
    #[serde(rename = "kiraSpace.pull.strategy")]
    pub kira_space_pull_strategy: String,
    #[serde(rename = "kiraSpace.gitHost.provider")]
    pub kira_space_git_host_provider: String,
    #[serde(rename = "kiraSpace.worktree.prepareScript")]
    pub kira_space_worktree_prepare_script: String,
    #[serde(rename = "kiraSpace.worktree.basePath")]
    pub kira_space_worktree_base_path: String,
    #[serde(rename = "kiraSpace.checkout.autoStash")]
    pub kira_space_checkout_auto_stash: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoSettingsGetParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoSettingsPatchWire {
    #[serde(
        rename = "kiraSpace.graph.pageSize",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_graph_page_size: Option<i64>,
    #[serde(
        rename = "kiraSpace.graph.scope",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_graph_scope: Option<String>,
    #[serde(
        rename = "kiraSpace.stash.showInGraph",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_stash_show_in_graph: Option<bool>,
    #[serde(
        rename = "kiraSpace.stash.includeUntracked",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_stash_include_untracked: Option<bool>,
    #[serde(
        rename = "kiraSpace.review.baseCandidates",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_review_base_candidates: Option<Vec<String>>,
    #[serde(
        rename = "kiraSpace.pull.strategy",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_pull_strategy: Option<String>,
    #[serde(
        rename = "kiraSpace.gitHost.provider",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_git_host_provider: Option<String>,
    #[serde(
        rename = "kiraSpace.worktree.prepareScript",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_worktree_prepare_script: Option<String>,
    #[serde(
        rename = "kiraSpace.worktree.basePath",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_worktree_base_path: Option<String>,
    #[serde(
        rename = "kiraSpace.checkout.autoStash",
        skip_serializing_if = "Option::is_none"
    )]
    pub kira_space_checkout_auto_stash: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoSettingsSetParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub patch: RepoSettingsPatchWire,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoSettingsChangedPayload {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub settings: RepoSettingsSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HostStatus {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestRecord {
    pub number: i64,
    pub title: String,
    pub url: String,
    pub state: String,
    #[serde(rename = "headRef")]
    pub head_ref: String,
    #[serde(rename = "headSha")]
    pub head_sha: String,
    #[serde(rename = "baseRef")]
    pub base_ref: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draft: bool,
    #[serde(
        rename = "reviewDecision",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub review_decision: String,
    #[serde(
        rename = "checksState",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub checks_state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestLookup {
    pub kind: String,
    #[serde(
        rename = "changeRequests",
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub change_requests: Vec<ChangeRequestRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<HostStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CommitResolveChangeRequestsParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BranchResolveChangeRequestParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BranchChangeRequestIndexParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchChangeRequest {
    pub name: String,
    #[serde(rename = "changeRequest")]
    pub change_request: ChangeRequestRecord,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchChangeRequestIndexResult {
    pub complete: bool,
    #[serde(rename = "syncedAt")]
    pub synced_at: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<BranchChangeRequest>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BranchSyncChangeRequestsParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wait: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ChangeRequestBrowserUrlParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub number: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestBrowserUrlResult {
    #[serde(deserialize_with = "crate::required")]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitHostInfoParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GitHostInfoResult {
    #[serde(deserialize_with = "crate::required")]
    pub host: Option<githost::Info>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestReviewStateResult {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<HostStatus>,
    #[serde(default)]
    pub host: githost::Info,
    #[serde(default)]
    pub number: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub state: String,
    #[serde(rename = "headSha", default)]
    pub head_sha: String,
    #[serde(rename = "localHeadSha", default)]
    pub local_head_sha: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub viewer: String,
    #[serde(default)]
    pub own: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ChangeRequestReviewStateParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    #[serde(skip_serializing_if = "crate::is_zero")]
    pub number: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ChangeRequestSubmitReviewParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub number: i64,
    pub event: String,
    pub body: String,
    #[serde(rename = "headSha")]
    pub head_sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ChangeRequestCommentParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub number: i64,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ChangeRequestLineCommentParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub number: i64,
    pub path: String,
    pub range: gitreview::LineRange,
    #[serde(rename = "headSha")]
    pub head_sha: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestLineCommentResult {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<HostStatus>,
    #[serde(rename = "headSha", default, skip_serializing_if = "String::is_empty")]
    pub head_sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestPostResult {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<HostStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WorktreeListParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeListResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub worktrees: Vec<gitsession::WorktreeEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PreflightWorktreeAddParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub path: String,
    pub mode: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(rename = "startPoint", skip_serializing_if = "String::is_empty")]
    pub start_point: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PreflightWorktreeRemoveParams {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub path: String,
}
