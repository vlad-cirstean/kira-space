use serde::{Deserialize, Serialize};

use crate::gitclient;
use crate::gitops;
use crate::gitpreflight;
use crate::gitreview;
use crate::porcelain;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommentReply {
    pub id: String,
    pub author: String,
    pub body: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommentEntry {
    pub id: String,
    pub path: String,
    pub range: gitreview::LineRange,
    pub body: String,
    pub anchor: gitreview::CommentAnchor,
    #[serde(rename = "anchorSha")]
    pub anchor_sha: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    pub kind: String,
    pub state: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub replies: Vec<CommentReply>,
    #[serde(rename = "sentAt", deserialize_with = "crate::required")]
    pub sent_at: Option<i64>,
    pub origin: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CommentListResult {
    pub at: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub comments: Vec<CommentEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AutoFetchEvent {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(rename = "autoFetch", deserialize_with = "crate::required")]
    pub auto_fetch: Option<gitpreflight::AutoFetchStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Event {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewFileStatus {
    pub kind: String,
    #[serde(rename = "changedSinceReview")]
    pub changed_since_review: bool,
    #[serde(
        rename = "reviewedAt",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reviewed_at: Option<i64>,
    #[serde(
        rename = "reviewedAtSha",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reviewed_at_sha: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewFileEntry {
    pub change: porcelain::FileChange,
    pub review: ReviewFileStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RangeFilesResult {
    #[serde(rename = "branchTip")]
    pub branch_tip: String,
    #[serde(rename = "mergeBase")]
    pub merge_base: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<ReviewFileEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewFileDiffResult {
    pub path: String,
    #[serde(rename = "deltaSource")]
    pub delta_source: String,
    pub body: porcelain::FileDiffBody,
    #[serde(rename = "reviewedRanges", deserialize_with = "crate::null_default")]
    pub reviewed_ranges: Vec<gitreview::LineRange>,
    #[serde(rename = "lineCount")]
    pub line_count: i64,
    #[serde(rename = "reviewedAtSha", deserialize_with = "crate::required")]
    pub reviewed_at_sha: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewSnapshotResult {
    pub kind: String,
    #[serde(deserialize_with = "crate::required")]
    pub text: Option<String>,
    #[serde(rename = "reviewedAtSha", deserialize_with = "crate::required")]
    pub reviewed_at_sha: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpRequest {
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mode: String,
    #[serde(
        rename = "discardLocalChanges",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub discard_local_changes: bool,
    #[serde(rename = "autoStash", skip_serializing_if = "std::ops::Not::not")]
    pub auto_stash: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(rename = "startPoint", skip_serializing_if = "String::is_empty")]
    pub start_point: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub checkout: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    pub force: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(
        rename = "includeUntracked",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub include_untracked: bool,
    #[serde(rename = "keepIndex", skip_serializing_if = "std::ops::Not::not")]
    pub keep_index: bool,
    #[serde(
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub paths: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha: String,
    #[serde(skip_serializing_if = "crate::is_zero")]
    pub index: i64,
    #[serde(rename = "restoreIndex", skip_serializing_if = "std::ops::Not::not")]
    pub restore_index: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(rename = "confirmToken", skip_serializing_if = "Option::is_none")]
    pub confirm_token: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpError {
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<OpError>,
    pub head: gitclient::HeadState,
    #[serde(rename = "inProgress", deserialize_with = "crate::required")]
    pub in_progress: Option<gitpreflight::InProgressOperation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileDiffResult {
    pub sha: String,
    #[serde(rename = "parentIndex")]
    pub parent_index: i64,
    #[serde(rename = "baseSha", deserialize_with = "crate::required")]
    pub base_sha: Option<String>,
    pub change: porcelain::FileChange,
    pub body: porcelain::FileDiffBody,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BlobResult {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub bytes: i64,
    #[serde(rename = "limitBytes", default, skip_serializing_if = "crate::is_zero")]
    pub limit_bytes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GoToTarget {
    pub kind: String,
    #[serde(rename = "absPath", default, skip_serializing_if = "String::is_empty")]
    pub abs_path: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub hunks: Vec<porcelain::DiffHunk>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rev: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RefsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<porcelain::RefRow>,
    #[serde(rename = "remoteBranches", deserialize_with = "crate::null_default")]
    pub remote_branches: Vec<porcelain::RefRow>,
    #[serde(deserialize_with = "crate::null_default")]
    pub tags: Vec<porcelain::RefRow>,
    pub head: gitclient::HeadState,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RemoteOpError {
    pub kind: String,
    pub message: String,
    #[serde(
        rename = "remoteMessage",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub remote_message: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RemoteOpResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RemoteOpError>,
    #[serde(deserialize_with = "crate::null_default")]
    pub updates: Vec<gitops::RefUpdate>,
    pub head: gitclient::HeadState,
    #[serde(rename = "inProgress", deserialize_with = "crate::required")]
    pub in_progress: Option<gitpreflight::InProgressOperation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RemoteProgress {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    pub remote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewRemovedEntry {
    pub id: String,
    pub origin: String,
    pub path: String,
    #[serde(rename = "reviewedAt")]
    pub reviewed_at: i64,
    #[serde(rename = "reviewedAtSha")]
    pub reviewed_at_sha: String,
    #[serde(rename = "contentKind")]
    pub content_kind: String,
    #[serde(deserialize_with = "crate::required")]
    pub range: Option<gitreview::LineRange>,
    #[serde(deserialize_with = "crate::required")]
    pub text: Option<String>,
    pub truncated: bool,
    #[serde(rename = "removedAt")]
    pub removed_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewRemovedResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub entries: Vec<ReviewRemovedEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StashShowResult {
    pub sha: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub changes: Vec<porcelain::FileChange>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeLockInfo {
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreePrunableInfo {
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeEntry {
    pub path: String,
    #[serde(deserialize_with = "crate::required")]
    pub head: Option<String>,
    #[serde(deserialize_with = "crate::required")]
    pub branch: Option<String>,
    #[serde(rename = "isBare")]
    pub is_bare: bool,
    #[serde(rename = "isDetached")]
    pub is_detached: bool,
    #[serde(rename = "isMain")]
    pub is_main: bool,
    #[serde(rename = "isCurrent")]
    pub is_current: bool,
    #[serde(deserialize_with = "crate::required")]
    pub locked: Option<WorktreeLockInfo>,
    #[serde(deserialize_with = "crate::required")]
    pub prunable: Option<WorktreePrunableInfo>,
    #[serde(rename = "openElsewhere")]
    pub open_elsewhere: bool,
}
