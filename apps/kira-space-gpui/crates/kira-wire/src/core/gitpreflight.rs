use std::borrow::Cow;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CheckoutTarget {
    pub kind: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CreatesTracking {
    pub branch: String,
    pub upstream: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InProgressKind(pub Cow<'static, str>);

impl InProgressKind {
    pub const MERGE: Self = Self(Cow::Borrowed("merge"));
    pub const CHERRY_PICK: Self = Self(Cow::Borrowed("cherryPick"));
    pub const REVERT: Self = Self(Cow::Borrowed("revert"));
    pub const REBASE: Self = Self(Cow::Borrowed("rebase"));
    pub const BISECT: Self = Self(Cow::Borrowed("bisect"));
    pub const UNMERGED_ONLY: Self = Self(Cow::Borrowed("unmergedOnly"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct InProgressOperation {
    pub kind: InProgressKind,
    #[serde(rename = "otherSha", default, skip_serializing_if = "Option::is_none")]
    pub other_sha: Option<String>,
    #[serde(rename = "headName", default, skip_serializing_if = "Option::is_none")]
    pub head_name: Option<String>,
    #[serde(rename = "conflictedPaths", deserialize_with = "crate::null_default")]
    pub conflicted_paths: Vec<String>,
    #[serde(rename = "canContinue")]
    pub can_continue: bool,
    #[serde(rename = "canAbort")]
    pub can_abort: bool,
    #[serde(rename = "isSequence")]
    pub is_sequence: bool,
    #[serde(rename = "unmergedCount")]
    pub unmerged_count: i64,
    #[serde(rename = "canSkip")]
    pub can_skip: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CheckoutBlocker {
    pub kind: String,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<InProgressOperation>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(
        rename = "worktreePath",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub worktree_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CheckoutPreflight {
    pub target: CheckoutTarget,
    pub detaches: bool,
    #[serde(
        rename = "createsTracking",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub creates_tracking: Option<CreatesTracking>,
    #[serde(deserialize_with = "crate::null_default")]
    pub carried: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub blockers: Vec<CheckoutBlocker>,
    pub verdict: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub routes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PullStrategy(pub Cow<'static, str>);

impl PullStrategy {
    pub const FF_ONLY: Self = Self(Cow::Borrowed("ff-only"));
    pub const MERGE: Self = Self(Cow::Borrowed("merge"));
    pub const REBASE: Self = Self(Cow::Borrowed("rebase"));
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PullStrategySource(pub Cow<'static, str>);

impl PullStrategySource {
    pub const EXPLICIT: Self = Self(Cow::Borrowed("explicit"));
    pub const SETTING: Self = Self(Cow::Borrowed("setting"));
    pub const BRANCH_CONFIG: Self = Self(Cow::Borrowed("branchConfig"));
    pub const PULL_CONFIG: Self = Self(Cow::Borrowed("pullConfig"));
    pub const DEFAULT: Self = Self(Cow::Borrowed("default"));
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PullRoute(pub Cow<'static, str>);

impl PullRoute {
    pub const STASH_AND_CARRY: Self = Self(Cow::Borrowed("stashAndCarry"));
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PullBlocker(pub Cow<'static, str>);

impl PullBlocker {
    pub const DIRTY_NON_FAST_FORWARD: Self = Self(Cow::Borrowed("dirtyNonFastForward"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PullPreflight {
    pub strategy: PullStrategy,
    pub source: PullStrategySource,
    #[serde(rename = "rebaseMerges")]
    pub rebase_merges: bool,
    #[serde(deserialize_with = "crate::required")]
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub dirty: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub routes: Vec<PullRoute>,
    #[serde(deserialize_with = "crate::null_default")]
    pub blockers: Vec<PullBlocker>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PushPreflight {
    #[serde(deserialize_with = "crate::required")]
    pub upstream: Option<String>,
    #[serde(rename = "wouldSetUpstream")]
    pub would_set_upstream: bool,
    pub ahead: i64,
    pub behind: i64,
    #[serde(rename = "remoteTip", deserialize_with = "crate::required")]
    pub remote_tip: Option<String>,
    #[serde(rename = "protectedBy", deserialize_with = "crate::required")]
    pub protected_by: Option<String>,
    #[serde(rename = "fastForward")]
    pub fast_forward: bool,
    #[serde(rename = "resolvedBranch")]
    pub resolved_branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StashBranchName {
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StashBranchPreflight {
    pub name: StashBranchName,
    pub checkout: CheckoutPreflight,
    pub verdict: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HeadState {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatusCounts {
    pub staged: i64,
    pub unstaged: i64,
    pub untracked: i64,
    pub unmerged: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatusUpstream {
    pub name: String,
    pub ahead: i64,
    pub behind: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AutoFetchStatus {
    pub state: String,
    pub kind: String,
    pub message: String,
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatusSummary {
    pub head: HeadState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<StatusUpstream>,
    pub counts: StatusCounts,
    #[serde(rename = "isClean")]
    pub is_clean: bool,
    #[serde(rename = "dirtyPaths", deserialize_with = "crate::null_default")]
    pub dirty_paths: Vec<String>,
    #[serde(rename = "dirtyTruncated")]
    pub dirty_truncated: bool,
    #[serde(rename = "inProgress", deserialize_with = "crate::required")]
    pub in_progress: Option<InProgressOperation>,
    #[serde(rename = "autoFetch", deserialize_with = "crate::required")]
    pub auto_fetch: Option<AutoFetchStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeAddBlocker {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(
        rename = "worktreePath",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub worktree_path: String,
    #[serde(
        rename = "startPoint",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub start_point: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeAddNote {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeAddPreflight {
    pub path: String,
    pub mode: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub blockers: Vec<WorktreeAddBlocker>,
    #[serde(deserialize_with = "crate::null_default")]
    pub notes: Vec<WorktreeAddNote>,
    pub verdict: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub routes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeRemoveBlocker {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeRemovePreflight {
    pub path: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub blockers: Vec<WorktreeRemoveBlocker>,
    #[serde(rename = "requiresTypedConfirmation")]
    pub requires_typed_confirmation: bool,
    #[serde(
        rename = "confirmToken",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub confirm_token: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub routes: Vec<String>,
    pub verdict: String,
}
