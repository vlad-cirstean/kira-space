use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::githost;
use crate::gitreview;
use crate::gitsession;
use crate::porcelain;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DetailsFolder {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct Jira {
    pub key: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LinkFace {
    pub host: String,
    #[serde(rename = "hostKind")]
    pub host_kind: String,
    pub primary: String,
    pub mono: bool,
    pub secondary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskJira {
    pub key: String,
    pub url: String,
    pub face: LinkFace,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DirtyEntry {
    pub code: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RemoteOpError {
    pub kind: String,
    pub message: String,
    #[serde(rename = "remoteMessage", deserialize_with = "crate::required")]
    pub remote_message: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Environment {
    pub name: String,
    #[serde(rename = "deployedShaScript")]
    pub deployed_sha_script: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoProblem {
    pub line: i64,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Repo {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub name: String,
    pub nickname: String,
    pub path: String,
    pub source: String,
    #[serde(rename = "usedByTasks")]
    pub used_by_tasks: bool,
    #[serde(
        rename = "integrationBranches",
        deserialize_with = "crate::null_default"
    )]
    pub integration_branches: Vec<String>,
    #[serde(rename = "prepareScript")]
    pub prepare_script: String,
    #[serde(rename = "prepareTimeout")]
    pub prepare_timeout: String,
    #[serde(rename = "worktreeBasePath")]
    pub worktree_base_path: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub environments: Vec<Environment>,
    pub file: String,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<RepoProblem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Folder {
    pub path: String,
    pub watch: bool,
    pub hidden: bool,
    #[serde(rename = "repoCount")]
    pub repo_count: i64,
    #[serde(rename = "hiddenCount")]
    pub hidden_count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReposResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub repos: Vec<Repo>,
    #[serde(deserialize_with = "crate::null_default")]
    pub folders: Vec<Folder>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FolderImportResult {
    pub folder: Folder,
    #[serde(deserialize_with = "crate::null_default")]
    pub imported: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LaunchSandbox {
    pub access: String,
    pub harden: bool,
    pub network: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub hosts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SandboxCoverage {
    pub access: String,
    pub network: String,
    pub harden: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SandboxDenial {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub op: String,
    pub target: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorkflowError {
    pub line: i64,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Playbook {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub phases: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PlaybookEntry {
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub path: String,
    pub hash: String,
    #[serde(deserialize_with = "crate::required")]
    pub playbook: Option<Playbook>,
    #[serde(deserialize_with = "crate::required")]
    pub error: Option<WorkflowError>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorkflowsResult {
    pub dir: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub playbooks: Vec<PlaybookEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PlaybookText {
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub path: String,
    pub text: String,
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WorktreeSetup {
    pub state: String,
    #[serde(rename = "startedAt")]
    pub started_at: i64,
    #[serde(rename = "finishedAt", deserialize_with = "crate::required")]
    pub finished_at: Option<i64>,
    #[serde(rename = "exitCode", deserialize_with = "crate::required")]
    pub exit_code: Option<i64>,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Deployment {
    pub env: String,
    #[serde(rename = "deployedSha")]
    pub deployed_sha: String,
    #[serde(rename = "checkedAt")]
    pub checked_at: i64,
    pub status: String,
    #[serde(rename = "missingCommits")]
    pub missing_commits: i64,
    pub note: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Integration {
    pub target: String,
    pub status: String,
    pub note: String,
    pub recorded: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequest {
    pub number: i64,
    pub title: String,
    pub state: String,
    pub url: String,
    #[serde(rename = "baseRef")]
    pub base_ref: String,
    #[serde(rename = "checksState")]
    pub checks_state: String,
    #[serde(
        rename = "reviewDecision",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub review_decision: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mergeable: String,
    #[serde(
        rename = "autoMerge",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub auto_merge: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviews: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchChanges {
    pub files: i64,
    pub added: i64,
    pub deleted: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchHolder {
    pub kind: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub worktree: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchDetached {
    pub worktree: String,
    pub holder: BranchHolder,
    pub head: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchPeer {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub attached: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Branch {
    pub id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub name: String,
    pub kind: String,
    pub owner: String,
    pub base: String,
    #[serde(rename = "baseBranchId")]
    pub base_branch_id: String,
    #[serde(rename = "baseOwner")]
    pub base_owner: String,
    #[serde(rename = "baseMissing")]
    pub base_missing: bool,
    #[serde(rename = "basePendingFrom")]
    pub base_pending_from: String,
    #[serde(
        rename = "baseInferred",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub base_inferred: bool,
    #[serde(
        rename = "remoteTip",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub remote_tip: String,
    #[serde(rename = "rebaseInProgress")]
    pub rebase_in_progress: bool,
    pub tip: String,
    pub ahead: i64,
    pub behind: i64,
    pub upstream: String,
    #[serde(rename = "upstreamAhead")]
    pub upstream_ahead: i64,
    #[serde(rename = "upstreamBehind")]
    pub upstream_behind: i64,
    #[serde(rename = "mergedIntoMain")]
    pub merged_into_main: bool,
    #[serde(rename = "mergedAt", deserialize_with = "crate::required")]
    pub merged_at: Option<i64>,
    pub worktree: String,
    #[serde(deserialize_with = "crate::required")]
    pub setup: Option<WorktreeSetup>,
    #[serde(deserialize_with = "crate::null_default")]
    pub integration: Vec<Integration>,
    #[serde(deserialize_with = "crate::null_default")]
    pub deployments: Vec<Deployment>,
    #[serde(
        rename = "conflictsIfRebased",
        deserialize_with = "crate::null_default"
    )]
    pub conflicts_if_rebased: Vec<String>,
    #[serde(rename = "conflictCheck")]
    pub conflict_check: String,
    #[serde(rename = "conflictCheckReason")]
    pub conflict_check_reason: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub dirty: Vec<DirtyEntry>,
    #[serde(rename = "dirtyToken")]
    pub dirty_token: String,
    #[serde(rename = "lastCommitAt", deserialize_with = "crate::required")]
    pub last_commit_at: Option<i64>,
    #[serde(rename = "diffStat", default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<BranchChanges>,
    #[serde(rename = "addedAt")]
    pub added_at: i64,
    pub origin: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub temp: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detached: Option<BranchDetached>,
    #[serde(
        rename = "branchMissing",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub branch_missing: bool,
    #[serde(
        rename = "unadoptedWorktree",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub unadopted_worktree: String,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub shared: Vec<BranchPeer>,
    #[serde(
        rename = "worktreeOp",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub worktree_op: String,
    #[serde(
        rename = "worktreeError",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub worktree_error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Pair {
    pub a: String,
    pub b: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub shared: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub conflicts: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checking: bool,
    #[serde(
        rename = "checkFailed",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub check_failed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewEvent {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(
        rename = "gitRepoId",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub git_repo_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Handover {
    pub id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "fromStepId")]
    pub from_step_id: String,
    #[serde(rename = "fromStepName")]
    pub from_step_name: String,
    #[serde(rename = "toStepId")]
    pub to_step_id: String,
    #[serde(rename = "toStepName")]
    pub to_step_name: String,
    pub body: String,
    pub source: String,
    pub state: String,
    pub finished: bool,
    pub dismissed: bool,
    pub edited: bool,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
    #[serde(
        rename = "fromTaskId",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub from_task_id: String,
    #[serde(
        rename = "fromTaskTitle",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub from_task_title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OrchestratorInfo {
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Task {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub owner: String,
    #[serde(deserialize_with = "crate::required")]
    pub jira: Option<TaskJira>,
    #[serde(rename = "hostUrl")]
    pub host_url: String,
    #[serde(rename = "hostLink", deserialize_with = "crate::required")]
    pub host_link: Option<githost::Link>,
    pub est: String,
    pub notes: String,
    pub color: i64,
    #[serde(rename = "branchIds", deserialize_with = "crate::null_default")]
    pub branch_ids: Vec<String>,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    pub step: String,
    pub status: String,
    pub done: bool,
    #[serde(rename = "handoverDrafts", deserialize_with = "crate::null_default")]
    pub handover_drafts: Vec<Handover>,
    #[serde(rename = "parentId", default, skip_serializing_if = "String::is_empty")]
    pub parent_id: String,
    #[serde(
        rename = "parentTitle",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub parent_title: String,
    #[serde(
        rename = "parentArchived",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub parent_archived: bool,
    #[serde(rename = "hostId", default, skip_serializing_if = "String::is_empty")]
    pub host_id: String,
    pub sandbox: LaunchSandbox,
    #[serde(rename = "sandboxDenial", deserialize_with = "crate::required")]
    pub sandbox_denial: Option<SandboxDenial>,
    pub orchestrator: OrchestratorInfo,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HandoversResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub handovers: Vec<Handover>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StepListEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goal: String,
    #[serde(rename = "onFail", default, skip_serializing_if = "String::is_empty")]
    pub on_fail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<StepListEntry>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TimelineActor {
    pub role: String,
    #[serde(
        rename = "sessionId",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub session_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Spawned {
    pub name: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub effort: String,
    pub worktree: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TimelineEvent {
    pub id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub at: i64,
    pub kind: String,
    pub actor: TimelineActor,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub steps: Vec<StepListEntry>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub step: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outcome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workflow: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(
        rename = "deliveredAt",
        default,
        skip_serializing_if = "crate::is_zero"
    )]
    pub delivered_at: i64,
    #[serde(rename = "sentAt", default, skip_serializing_if = "crate::is_zero")]
    pub sent_at: i64,
    #[serde(
        rename = "mailState",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub mail_state: String,
    #[serde(
        rename = "fromTitle",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub from_title: String,
    #[serde(
        rename = "offRoute",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub off_route: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub decision: String,
    #[serde(rename = "finishOf", default, skip_serializing_if = "String::is_empty")]
    pub finish_of: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<Spawned>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub request: String,
    #[serde(rename = "branchId", default, skip_serializing_if = "String::is_empty")]
    pub branch_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub branch: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub attempt: i64,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub count: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reminder: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resumed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ended: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub code: i64,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub number: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cause: String,
    #[serde(rename = "childId", default, skip_serializing_if = "String::is_empty")]
    pub child_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub op: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<LaunchSandbox>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TimelineStep {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goal: String,
    #[serde(rename = "onFail", default, skip_serializing_if = "String::is_empty")]
    pub on_fail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    pub mark: String,
    pub repeats: i64,
    pub closed: i64,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub steps: Vec<TimelineStep>,
    #[serde(
        rename = "offPlaybook",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub off_playbook: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub divergence: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskTimeline {
    #[serde(deserialize_with = "crate::null_default")]
    pub events: Vec<TimelineEvent>,
    #[serde(deserialize_with = "crate::null_default")]
    pub steps: Vec<TimelineStep>,
    #[serde(rename = "stepsText")]
    pub steps_text: String,
    pub closed: i64,
    pub total: i64,
    pub current: String,
    pub status: String,
    pub playbook: String,
    #[serde(rename = "playbookFound")]
    pub playbook_found: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AddNoteArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskProofStep {
    pub ordinal: i64,
    pub id: String,
    pub description: String,
    pub view: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskProof {
    #[serde(rename = "proofId")]
    pub proof_id: String,
    pub name: String,
    pub summary: String,
    #[serde(rename = "closedAt")]
    pub closed_at: i64,
    #[serde(rename = "linkedAt")]
    pub linked_at: i64,
    pub slug: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub rev: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub steps: Vec<TaskProofStep>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskProofsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub proofs: Vec<TaskProof>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DbAuditLimit {
    pub name: String,
    pub threshold: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DbAuditApproval {
    pub id: String,
    pub subject: String,
    pub reason: String,
    pub stage: String,
    pub outcome: String,
    #[serde(rename = "raisedAt")]
    pub raised_at: i64,
    #[serde(rename = "resolvedAt", deserialize_with = "crate::required")]
    pub resolved_at: Option<i64>,
    #[serde(rename = "exemptionLimits", deserialize_with = "crate::null_default")]
    pub exemption_limits: Vec<DbAuditLimit>,
    #[serde(rename = "exemptionReason")]
    pub exemption_reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DbAuditEntry {
    pub id: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "stepId")]
    pub step_id: String,
    #[serde(rename = "stepName")]
    pub step_name: String,
    pub tool: String,
    #[serde(rename = "connectionName")]
    pub connection_name: String,
    pub mode: String,
    pub target: String,
    pub statement: String,
    #[serde(rename = "statementLen")]
    pub statement_len: i64,
    #[serde(rename = "statementWithheld")]
    pub statement_withheld: bool,
    #[serde(rename = "statementTruncated")]
    pub statement_truncated: bool,
    pub summary: String,
    pub status: String,
    pub error: String,
    #[serde(rename = "startedAt")]
    pub started_at: i64,
    #[serde(rename = "durationMs", deserialize_with = "crate::required")]
    pub duration_ms: Option<i64>,
    #[serde(deserialize_with = "crate::null_default")]
    pub approvals: Vec<DbAuditApproval>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DbAuditArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub limit: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DbAuditResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub entries: Vec<DbAuditEntry>,
    pub total: i64,
}

pub use crate::bridge::DbAuditEvent;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UpdateHandoverArgs {
    pub id: String,
    pub body: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Plan {
    #[serde(deserialize_with = "crate::null_default")]
    pub day: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub order: Vec<String>,
    #[serde(rename = "queuedAfter", deserialize_with = "crate::null_default")]
    pub queued_after: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub unpushed: BTreeMap<String, bool>,
    #[serde(deserialize_with = "crate::null_default")]
    pub backlog: Vec<String>,
    #[serde(rename = "orderRev")]
    pub order_rev: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HistoryEntry {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "parentId", default, skip_serializing_if = "String::is_empty")]
    pub parent_id: String,
    pub title: String,
    #[serde(rename = "jiraKey", default, skip_serializing_if = "String::is_empty")]
    pub jira_key: String,
    #[serde(rename = "codeRepoIds", deserialize_with = "crate::null_default")]
    pub code_repo_ids: Vec<String>,
    #[serde(rename = "mergedAt", deserialize_with = "crate::required")]
    pub merged_at: Option<i64>,
    #[serde(rename = "archivedAt")]
    pub archived_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArchivedBranch {
    pub id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub name: String,
    #[serde(rename = "addedAt")]
    pub added_at: i64,
    pub removed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArchivedTask {
    pub task: Task,
    #[serde(rename = "archivedAt")]
    pub archived_at: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<ArchivedBranch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoState {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(rename = "mainName")]
    pub main_name: String,
    pub remote: String,
    #[serde(rename = "lastFetchAt", deserialize_with = "crate::required")]
    pub last_fetch_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub updating: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct UnattachedWorktree {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub path: String,
    pub branch: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub candidates: Vec<String>,
    #[serde(rename = "seenAt")]
    pub seen_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Board {
    #[serde(deserialize_with = "crate::null_default")]
    pub tasks: Vec<Task>,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<Branch>,
    pub plan: Plan,
    #[serde(deserialize_with = "crate::null_default")]
    pub pairs: Vec<Pair>,
    #[serde(deserialize_with = "crate::null_default")]
    pub repos: Vec<RepoState>,
    #[serde(rename = "worktreeBasePath")]
    pub worktree_base_path: String,
    #[serde(rename = "autofetchMinutes")]
    pub autofetch_minutes: i64,
    #[serde(rename = "sandboxCoverage")]
    pub sandbox_coverage: SandboxCoverage,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub unattached: Vec<UnattachedWorktree>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AttachWorktreeArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoHost {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub kind: String,
    #[serde(deserialize_with = "crate::required")]
    pub host: Option<githost::Info>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangeRequestsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub repos: Vec<RepoHost>,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: BTreeMap<String, ChangeRequest>,
    #[serde(rename = "branchUrls", deserialize_with = "crate::null_default")]
    pub branch_urls: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CandidateBranch {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub name: String,
    pub author: String,
    #[serde(rename = "lastCommitAt")]
    pub last_commit_at: i64,
    #[serde(rename = "remoteOnly")]
    pub remote_only: bool,
    pub mine: bool,
    pub upstream: String,
    pub current: bool,
    pub subject: String,
    pub worktree: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CandidateBranchesArgs {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CandidateBranchesResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<CandidateBranch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AddExistingBranchResult {
    pub task: Task,
    pub branch: Branch,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MergedInto {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoRefresh {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(rename = "refsChanged")]
    pub refs_changed: i64,
    #[serde(rename = "mergedInto", deserialize_with = "crate::null_default")]
    pub merged_into: Vec<MergedInto>,
    #[serde(deserialize_with = "crate::required")]
    pub error: Option<RemoteOpError>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RefreshResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub repos: Vec<RepoRefresh>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ForcePushResult {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(deserialize_with = "crate::required")]
    pub error: Option<RemoteOpError>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchRisk {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub worktree: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub dirty: Vec<DirtyEntry>,
    pub unmerged: i64,
    pub blocked: String,
    #[serde(rename = "dirtyToken")]
    pub dirty_token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArchiveRisk {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<BranchRisk>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RequiredService {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub script: String,
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub params: BTreeMap<String, Vec<String>>,
    pub state: String,
    #[serde(rename = "runId")]
    pub run_id: String,
    pub problem: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RequiredServices {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RequiredService>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogChunk {
    pub seq: i64,
    pub at: i64,
    pub stream: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogPage {
    pub kind: String,
    pub id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub chunks: Vec<LogChunk>,
    #[serde(rename = "nextSeq")]
    pub next_seq: i64,
    pub done: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RunSandboxBadge {
    pub access: String,
    pub enforced: bool,
    pub denials: i64,
    pub last: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Session {
    pub id: String,
    #[serde(rename = "agentSessionId")]
    pub agent_session_id: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub mode: String,
    pub state: String,
    pub activity: String,
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub resumes: String,
    pub cwd: String,
    #[serde(rename = "startedAt")]
    pub started_at: i64,
    #[serde(rename = "lastActiveAt")]
    pub last_active_at: i64,
    pub background: i64,
    #[serde(rename = "lastTool", default, skip_serializing_if = "String::is_empty")]
    pub last_tool: String,
    #[serde(
        rename = "lastMessage",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub last_message: String,
    #[serde(
        rename = "lastMessageAt",
        default,
        skip_serializing_if = "crate::is_zero"
    )]
    pub last_message_at: i64,
    pub unseen: bool,
    #[serde(deserialize_with = "crate::required")]
    pub sandbox: Option<RunSandboxBadge>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SessionsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub sessions: Vec<Session>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SessionLastMessageArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SessionLastMessageResult {
    pub text: String,
    pub at: i64,
    pub cut: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Launch {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub command: String,
    pub cwd: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BoardChangedEvent {
    pub refs: bool,
    #[serde(rename = "taskIds", deserialize_with = "crate::null_default")]
    pub task_ids: Vec<String>,
    pub history: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HistoryResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub history: Vec<HistoryEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogEvent {
    pub kind: String,
    pub id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub chunks: Vec<LogChunk>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpenSessionEvent {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BaseChoice {
    pub r#ref: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CreateTaskArgs {
    pub title: String,
    pub jira: Option<Jira>,
    #[serde(rename = "linkText", skip_serializing_if = "String::is_empty")]
    pub link_text: String,
    #[serde(rename = "hostUrl")]
    pub host_url: String,
    pub notes: String,
    #[serde(rename = "codeRepoIds", deserialize_with = "crate::null_default")]
    pub code_repo_ids: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub bases: BTreeMap<String, BaseChoice>,
    pub day: Option<String>,
    #[serde(rename = "hostId", skip_serializing_if = "String::is_empty")]
    pub host_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub jira: Option<Jira>,
    #[serde(rename = "clearJira")]
    pub clear_jira: bool,
    #[serde(rename = "hostUrl")]
    pub host_url: Option<String>,
    pub est: Option<String>,
    pub color: Option<i64>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub done: Option<bool>,
    pub sandbox: Option<LaunchSandbox>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UpdateTaskArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub patch: TaskPatch,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AddTaskRepoArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub base: Option<BaseChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetTaskBranchArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub name: String,
    pub existing: bool,
    #[serde(rename = "discardToken")]
    pub discard_token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemoveTaskRowArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "discardToken")]
    pub discard_token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ArchiveTaskArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "discardTokens", deserialize_with = "crate::null_default")]
    pub discard_tokens: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AckSandboxDenialArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UpdateTaskRepoArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AddExistingBranchArgs {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub name: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct HostLinkArgs {
    pub url: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LinkTextArgs {
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LinkReading {
    pub kind: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HostLinkTarget {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    pub remote: String,
    pub branch: String,
    #[serde(rename = "headOwner")]
    pub head_owner: String,
    pub fork: bool,
    pub author: String,
    #[serde(rename = "changeRequest", deserialize_with = "crate::required")]
    pub change_request: Option<ChangeRequest>,
    #[serde(rename = "onTaskId")]
    pub on_task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetPlanArgs {
    #[serde(rename = "orderRev")]
    pub order_rev: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub order: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub days: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetQueuedAfterArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "afterBranchId")]
    pub after_branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RefreshArgs {
    #[serde(rename = "codeRepoIds", deserialize_with = "crate::null_default")]
    pub code_repo_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BranchArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StartAdHocArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub provider: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StartTaskArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub provider: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ShelveTaskArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub shelf: String,
    #[serde(rename = "beforeId")]
    pub before_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CaptureTaskArgs {
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    pub day: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileNameArgs {
    #[serde(rename = "fileName")]
    pub file_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SavePlaybookArgs {
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ImportPlaybookArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct NewPlaybookArgs {
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FolderArgs {
    pub path: String,
    pub watch: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FolderHiddenArgs {
    pub path: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PathArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RecordMergeArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BeginMergeArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub target: String,
    pub push: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WindowKeyArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileOpen {
    pub path: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub line: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FilesWindowArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(skip_serializing_if = "crate::is_zero")]
    pub line: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskFileGoToTargetArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub rev: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskFilesWindowTarget {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<FileOpen>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWindowTarget {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(rename = "gitRepoId")]
    pub git_repo_id: String,
    pub branch: String,
    pub base: String,
    pub worktree: String,
    #[serde(rename = "changeRequest")]
    pub change_request: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorking {
    pub worktree: String,
    pub head: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<porcelain::FileChange>,
    #[serde(deserialize_with = "crate::null_default")]
    pub reviews: BTreeMap<String, gitsession::ReviewFileStatus>,
    #[serde(deserialize_with = "crate::null_default")]
    pub promoted: Vec<String>,
    #[serde(rename = "contentHashes", deserialize_with = "crate::null_default")]
    pub content_hashes: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorkingFileReview {
    pub path: String,
    pub body: porcelain::FileDiffBody,
    #[serde(rename = "reviewedRanges", deserialize_with = "crate::null_default")]
    pub reviewed_ranges: Vec<gitreview::LineRange>,
    #[serde(rename = "lineCount")]
    pub line_count: i64,
    #[serde(rename = "contentKind")]
    pub content_kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewWorkingMarkArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
    pub reviewed: bool,
    pub ranges: Option<Vec<gitreview::LineRange>>,
    #[serde(
        rename = "contentHashes",
        deserialize_with = "crate::null_default",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub content_hashes: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorkingMarkFile {
    pub path: String,
    pub review: gitsession::ReviewFileStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorkingMarkResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<ReviewWorkingMarkFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorkingCommentsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub comments: Vec<gitsession::CommentEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewWorkingCommentAddArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub path: String,
    pub range: gitreview::LineRange,
    pub body: String,
    pub kind: String,
    #[serde(rename = "contentHash", skip_serializing_if = "String::is_empty")]
    pub content_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewWorkingDiffArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewWorkingStampArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWorkingStamp {
    pub stamp: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RefSync {
    pub name: String,
    pub short: String,
    pub local: bool,
    pub twin: String,
    pub ahead: i64,
    pub behind: i64,
    pub state: String,
    pub worktree: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewSync {
    pub remote: String,
    #[serde(rename = "lastFetchAt", deserialize_with = "crate::required")]
    pub last_fetch_at: Option<i64>,
    pub branch: RefSync,
    pub base: RefSync,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewUpdateLocalArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub side: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewFetchResult {
    #[serde(deserialize_with = "crate::required")]
    pub error: Option<RemoteOpError>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ForwardReviewArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub approve: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ForwardReviewResult {
    pub count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewBranchComments {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub repo: String,
    pub branch: String,
    #[serde(rename = "gitRepoId")]
    pub git_repo_id: String,
    pub unsent: i64,
    #[serde(rename = "sendBlocked")]
    pub send_blocked: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub comments: Vec<gitsession::CommentEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskReviewComments {
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<ReviewBranchComments>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelForwardItem {
    pub key: String,
    pub kind: String,
    pub label: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ForwardTarget {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub badge: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelForward {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<PanelForwardItem>,
    #[serde(deserialize_with = "crate::null_default")]
    pub targets: Vec<ForwardTarget>,
    pub unreachable: i64,
    pub dropped: i64,
    pub preview: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelForwardFailure {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelForwardResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub sent: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub ended: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub failed: Vec<PanelForwardFailure>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewForwardText {
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReadLogArgs {
    pub kind: String,
    pub id: String,
    #[serde(rename = "afterSeq")]
    pub after_seq: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TakeOverArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "stopIfRunning")]
    pub stop_if_running: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestartSessionArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CloseSessionArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MarkSessionSeenArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StartBranchArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SendArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FocusSessionArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetBranchTempArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub temp: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetBranchBaseArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub base: BaseChoice,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OntoArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub onto: Option<BaseChoice>,
    #[serde(rename = "queueWith")]
    pub queue_with: String,
    pub push: bool,
    pub autostash: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RebaseStackItem {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub name: String,
    pub worktree: String,
    #[serde(rename = "ontoRef")]
    pub onto_ref: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RebaseBlocker {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RebasePreview {
    pub prompt: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub stack: Vec<RebaseStackItem>,
    #[serde(deserialize_with = "crate::null_default")]
    pub blockers: Vec<RebaseBlocker>,
    #[serde(rename = "noOp")]
    pub no_op: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AskArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub request: String,
    pub onto: Option<BaseChoice>,
    #[serde(rename = "queueWith")]
    pub queue_with: String,
    pub push: bool,
    pub autostash: bool,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AskResult {
    pub delivered: bool,
    #[serde(rename = "noOp")]
    pub no_op: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RepoBranchesArgs {
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BasePick {
    pub name: String,
    pub local: bool,
    pub remote: bool,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "taskTitle")]
    pub task_title: String,
    pub draft: bool,
    pub excluded: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RepoBranches {
    #[serde(rename = "mainName")]
    pub main_name: String,
    pub previous: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<BasePick>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArtifactFound {
    #[serde(rename = "handoverId")]
    pub handover_id: String,
    pub state: String,
    #[serde(rename = "fromStep")]
    pub from_step: String,
    #[serde(rename = "toStep")]
    pub to_step: String,
    #[serde(rename = "fromTask")]
    pub from_task: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Artifact {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub url: String,
    pub r#ref: String,
    pub status: String,
    pub repo: String,
    pub source: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(
        rename = "foundIn",
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub found_in: Vec<ArtifactFound>,
    pub category: String,
    pub face: LinkFace,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArtifactGap {
    pub source: String,
    pub repo: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ArtifactsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub artifacts: Vec<Artifact>,
    #[serde(deserialize_with = "crate::null_default")]
    pub gaps: Vec<ArtifactGap>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AddLinkArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct EditLinkArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub slot: String,
    pub id: String,
    pub text: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LinkResult {
    pub filed: String,
    pub kind: String,
    #[serde(deserialize_with = "crate::required")]
    pub artifact: Option<Artifact>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RemoveArtifactArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DismissFoundLinkArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub url: String,
}
