use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::runoutcome;
use crate::scripts;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TaskChoice {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct BranchChoice {
    pub id: String,
    pub label: String,
    pub disabled: bool,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Needs {
    #[serde(deserialize_with = "crate::null_default")]
    pub tasks: Vec<TaskChoice>,
    #[serde(deserialize_with = "crate::null_default")]
    pub branches: Vec<BranchChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RunAde {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "taskTitle")]
    pub task_title: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "branchLabel")]
    pub branch_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ListArgs {
    pub limit: i64,
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct IdArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ResolveDirArgs {
    #[serde(rename = "scriptId")]
    pub script_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ResumeCommandArgs {
    #[serde(rename = "runId")]
    pub run_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReadLogArgs {
    pub id: String,
    #[serde(rename = "afterSeq")]
    pub after_seq: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct NextFiresArgs {
    pub cron: String,
    pub timezone: String,
    pub count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ScheduleArgs {
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub secrets: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ScheduleStartArgs {
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub secrets: BTreeMap<String, Vec<String>>,
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfirmArgs {
    #[serde(rename = "runId")]
    pub run_id: String,
    pub hash: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub secrets: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogChunk {
    pub seq: i64,
    pub stream: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogPush {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub chunks: Vec<LogChunk>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RunArgs {
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub params: BTreeMap<String, Vec<String>>,
    pub prompt: Option<String>,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "listTasks")]
    pub list_tasks: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EnvVar {
    pub name: String,
    pub value: String,
    pub secret: bool,
    #[serde(rename = "fromVar")]
    pub from_var: String,
    pub saved: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Preview {
    pub kind: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub missing: Vec<String>,
    pub blocker: String,
    #[serde(rename = "secretIssue")]
    pub secret_issue: String,
    pub dir: scripts::Dir,
    pub body: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub prompt: Vec<scripts::Part>,
    pub suffix: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub env: Vec<EnvVar>,
    #[serde(rename = "envSkipped", deserialize_with = "crate::null_default")]
    pub env_skipped: Vec<String>,
    #[serde(rename = "envSecret")]
    pub env_secret: bool,
    pub command: String,
    pub model: String,
    #[serde(rename = "maxBudgetUsd")]
    pub max_budget_usd: f64,
    pub timeout: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub tools: Vec<String>,
    #[serde(rename = "allowedTools", deserialize_with = "crate::null_default")]
    pub allowed_tools: Vec<String>,
    #[serde(rename = "mcpServers", deserialize_with = "crate::null_default")]
    pub mcp_servers: Vec<String>,
    pub hash: String,
    pub needs: Needs,
    #[serde(deserialize_with = "crate::required")]
    pub ade: Option<RunAde>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StartArgs {
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub params: BTreeMap<String, Vec<String>>,
    pub prompt: Option<String>,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "listTasks")]
    pub list_tasks: bool,
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TerminalStart {
    pub token: String,
    pub cwd: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Started {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(deserialize_with = "crate::required")]
    pub terminal: Option<TerminalStart>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogPage {
    #[serde(deserialize_with = "crate::null_default")]
    pub chunks: Vec<LogChunk>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Trigger(pub Cow<'static, str>);

impl Trigger {
    pub const TERMINAL: Self = Self(Cow::Borrowed("terminal"));
    pub const MANUAL: Self = Self(Cow::Borrowed("manual"));
    pub const ADE: Self = Self(Cow::Borrowed("ade"));
    pub const SCHEDULED: Self = Self(Cow::Borrowed("scheduled"));
    pub const MCP: Self = Self(Cow::Borrowed("mcp"));
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RunParam {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreItem {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(rename = "scriptName")]
    pub script_name: String,
    pub color: String,
    pub kind: String,
    pub trigger: Trigger,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "taskTitle")]
    pub task_title: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "branchLabel")]
    pub branch_label: String,
    pub cwd: String,
    pub command: String,
    pub model: String,
    pub resume: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub params: Vec<RunParam>,
    #[serde(rename = "endedAt")]
    pub ended_at: i64,
    pub hash: String,
    pub status: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreState {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RestoreItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestoreChoice {
    #[serde(rename = "runId")]
    pub run_id: String,
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestoreArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RestoreChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreOutcome {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(deserialize_with = "crate::required")]
    pub started: Option<Started>,
    pub code: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RestoreOutcome>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ResumeLaunch {
    pub command: String,
    pub token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RunTools {
    #[serde(deserialize_with = "crate::null_default")]
    pub tools: Vec<String>,
    #[serde(rename = "allowedTools", deserialize_with = "crate::null_default")]
    pub allowed_tools: Vec<String>,
    #[serde(rename = "mcpServers", deserialize_with = "crate::null_default")]
    pub mcp_servers: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Run {
    pub id: String,
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(rename = "scriptName")]
    pub script_name: String,
    pub color: String,
    pub kind: String,
    pub trigger: Trigger,
    pub state: String,
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cwd: String,
    pub command: String,
    #[serde(deserialize_with = "crate::required")]
    pub outcome: Option<runoutcome::Outcome>,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "startedAt", deserialize_with = "crate::required")]
    pub started_at: Option<i64>,
    #[serde(rename = "finishedAt", deserialize_with = "crate::required")]
    pub finished_at: Option<i64>,
    pub model: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub provider: String,
    pub prompt: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub params: Vec<RunParam>,
    pub tools: RunTools,
    #[serde(rename = "resumedFrom")]
    pub resumed_from: String,
    pub resumable: bool,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "taskTitle")]
    pub task_title: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "branchLabel")]
    pub branch_label: String,
}
