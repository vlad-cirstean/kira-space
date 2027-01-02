use crate::Json;
use crate::execcmd;
use crate::execrules;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeRepo {
    pub id: String,
    pub name: String,
    pub root: String,
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(rename = "sortOrder")]
    pub sort_order: i64,
    pub color: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DataSettings {
    #[serde(rename = "defaultPageSize")]
    pub default_page_size: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CacheSettings {
    #[serde(rename = "l2BudgetMb")]
    pub l2_budget_mb: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DbMcpSettings {
    #[serde(rename = "serverEnabled")]
    pub server_enabled: bool,
    #[serde(rename = "previewResponses")]
    pub preview_responses: bool,
    #[serde(rename = "focusOnApproval")]
    pub focus_on_approval: bool,
    #[serde(rename = "execRules", deserialize_with = "crate::null_default")]
    pub exec_rules: Vec<execrules::Rule>,
    #[serde(rename = "execDefaults", deserialize_with = "crate::null_default")]
    pub exec_defaults: BTreeMap<String, execcmd::Levels>,
    #[serde(rename = "execReview", deserialize_with = "crate::null_default")]
    pub exec_review: BTreeMap<String, execcmd::ReviewClasses>,
    #[serde(rename = "execRulesInvalid")]
    pub exec_rules_invalid: bool,
    #[serde(rename = "keptRetentionMinutes")]
    pub kept_retention_minutes: i64,
    #[serde(rename = "execTool")]
    pub exec_tool: bool,
    #[serde(rename = "execUnknown")]
    pub exec_unknown: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ApiSettings {
    #[serde(rename = "httpVersion")]
    pub http_version: String,
    #[serde(rename = "requestTimeoutMs")]
    pub request_timeout_ms: i64,
    #[serde(rename = "maxResponseMb")]
    pub max_response_mb: i64,
    #[serde(rename = "sslVerify")]
    pub ssl_verify: bool,
    #[serde(rename = "followRedirects")]
    pub follow_redirects: bool,
    #[serde(rename = "maxRedirects")]
    pub max_redirects: i64,
    #[serde(rename = "disableCookieJar")]
    pub disable_cookie_jar: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DataPatch {
    #[serde(rename = "defaultPageSize", skip_serializing_if = "Option::is_none")]
    pub default_page_size: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CachePatch {
    #[serde(rename = "l2BudgetMb", skip_serializing_if = "Option::is_none")]
    pub l2_budget_mb: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ApiPatch {
    #[serde(rename = "httpVersion", skip_serializing_if = "Option::is_none")]
    pub http_version: Option<String>,
    #[serde(rename = "requestTimeoutMs", skip_serializing_if = "Option::is_none")]
    pub request_timeout_ms: Option<i64>,
    #[serde(rename = "maxResponseMb", skip_serializing_if = "Option::is_none")]
    pub max_response_mb: Option<i64>,
    #[serde(rename = "sslVerify", skip_serializing_if = "Option::is_none")]
    pub ssl_verify: Option<bool>,
    #[serde(rename = "followRedirects", skip_serializing_if = "Option::is_none")]
    pub follow_redirects: Option<bool>,
    #[serde(rename = "maxRedirects", skip_serializing_if = "Option::is_none")]
    pub max_redirects: Option<i64>,
    #[serde(rename = "disableCookieJar", skip_serializing_if = "Option::is_none")]
    pub disable_cookie_jar: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DbMcpPatch {
    #[serde(rename = "serverEnabled", skip_serializing_if = "Option::is_none")]
    pub server_enabled: Option<bool>,
    #[serde(rename = "previewResponses", skip_serializing_if = "Option::is_none")]
    pub preview_responses: Option<bool>,
    #[serde(rename = "focusOnApproval", skip_serializing_if = "Option::is_none")]
    pub focus_on_approval: Option<bool>,
    #[serde(rename = "execRules", skip_serializing_if = "Option::is_none")]
    pub exec_rules: Option<Vec<execrules::Rule>>,
    #[serde(rename = "execDefaults", skip_serializing_if = "Option::is_none")]
    pub exec_defaults: Option<BTreeMap<String, execcmd::Levels>>,
    #[serde(rename = "execReview", skip_serializing_if = "Option::is_none")]
    pub exec_review: Option<BTreeMap<String, execcmd::ReviewClasses>>,
    #[serde(
        rename = "keptRetentionMinutes",
        skip_serializing_if = "Option::is_none"
    )]
    pub kept_retention_minutes: Option<i64>,
    #[serde(rename = "execTool", skip_serializing_if = "Option::is_none")]
    pub exec_tool: Option<bool>,
    #[serde(rename = "execUnknown", skip_serializing_if = "Option::is_none")]
    pub exec_unknown: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelProject {
    pub visible: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelAde {
    pub width: f64,
    #[serde(rename = "sideOpen")]
    pub side_open: bool,
    #[serde(rename = "sideWidth")]
    pub side_width: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelCellEditor {
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProjectSize {
    pub width: f64,
    #[serde(rename = "widthUserSet")]
    pub width_user_set: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OperationsSize {
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PanelSizes {
    pub project: ProjectSize,
    pub operations: OperationsSize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LayoutPanel {
    pub project: PanelProject,
    pub ade: PanelAde,
    #[serde(rename = "cellEditor")]
    pub cell_editor: PanelCellEditor,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Layout {
    pub panel: LayoutPanel,
    #[serde(deserialize_with = "crate::null_default")]
    pub modes: BTreeMap<String, PanelSizes>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PanelProjectPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProjectSizePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(rename = "widthUserSet", skip_serializing_if = "Option::is_none")]
    pub width_user_set: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OperationsSizePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PanelSizesPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSizePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operations: Option<OperationsSizePatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PanelAdePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(rename = "sideOpen", skip_serializing_if = "Option::is_none")]
    pub side_open: Option<bool>,
    #[serde(rename = "sideWidth", skip_serializing_if = "Option::is_none")]
    pub side_width: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PanelCellEditorPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PanelsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<PanelProjectPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ade: Option<PanelAdePatch>,
    #[serde(rename = "cellEditor", skip_serializing_if = "Option::is_none")]
    pub cell_editor: Option<PanelCellEditorPatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LayoutPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<PanelsPatch>,
    #[serde(
        deserialize_with = "crate::null_default",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub modes: BTreeMap<String, PanelSizesPatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobileDevice {
    pub id: String,
    pub label: String,
    #[serde(rename = "userAgent")]
    pub user_agent: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "lastSeenAt")]
    pub last_seen_at: i64,
    #[serde(rename = "lastIp")]
    pub last_ip: String,
    #[serde(rename = "revokedAt", deserialize_with = "crate::required")]
    pub revoked_at: Option<i64>,
    #[serde(rename = "expiresAt")]
    pub expires_at: i64,
    #[serde(rename = "canWrite")]
    pub can_write: bool,
    #[serde(rename = "canAgentInput")]
    pub can_agent_input: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdvancedSettings {
    #[serde(rename = "gitLogLevel")]
    pub git_log_level: String,
    #[serde(rename = "notifyPrompts")]
    pub notify_prompts: bool,
    #[serde(rename = "opLogRetentionDays")]
    pub op_log_retention_days: i64,
    #[serde(rename = "expensiveQueryRows")]
    pub expensive_query_rows: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Appearance {
    #[serde(rename = "fontFamily")]
    pub font_family: String,
    #[serde(rename = "fontSize")]
    pub font_size: i64,
    #[serde(rename = "rowDensity")]
    pub row_density: String,
    #[serde(rename = "wordWrap")]
    pub word_wrap: bool,
    #[serde(rename = "rowColoring")]
    pub row_coloring: bool,
    #[serde(rename = "inlineBlame")]
    pub inline_blame: bool,
    #[serde(rename = "dateFormat")]
    pub date_format: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GitSettings {
    #[serde(rename = "protectedBranches", deserialize_with = "crate::null_default")]
    pub protected_branches: Vec<String>,
    #[serde(rename = "fetchAutoIntervalMinutes")]
    pub fetch_auto_interval_minutes: i64,
    #[serde(rename = "gitPath")]
    pub git_path: String,
    #[serde(rename = "graphFontSize")]
    pub graph_font_size: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdeSettings {
    #[serde(rename = "historyDays")]
    pub history_days: i64,
    #[serde(rename = "offDays", deserialize_with = "crate::null_default")]
    pub off_days: Vec<String>,
    #[serde(rename = "workWeekendDays", deserialize_with = "crate::null_default")]
    pub work_weekend_days: Vec<String>,
    #[serde(rename = "workdayHours")]
    pub workday_hours: f64,
    #[serde(rename = "spanDayShare")]
    pub span_day_share: f64,
    #[serde(rename = "headlessSettingSources")]
    pub headless_setting_sources: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentSettings {
    pub provider: String,
    pub hermetic: bool,
    #[serde(rename = "keepAwakeWithAgents")]
    pub keep_awake_with_agents: bool,
    #[serde(rename = "notifyEnabled")]
    pub notify_enabled: bool,
    #[serde(rename = "notifyOnFinished")]
    pub notify_on_finished: bool,
    #[serde(rename = "notifyOnNeedsInput")]
    pub notify_on_needs_input: bool,
    #[serde(rename = "notifyOnRunEnded")]
    pub notify_on_run_ended: bool,
    #[serde(rename = "notifyIncludeMessage")]
    pub notify_include_message: bool,
    #[serde(rename = "usageEnabled")]
    pub usage_enabled: bool,
    #[serde(rename = "stopGate")]
    pub stop_gate: bool,
    #[serde(rename = "confirmTaskCreate")]
    pub confirm_task_create: bool,
    #[serde(rename = "stepAgentsSpawn")]
    pub step_agents_spawn: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobileSettings {
    pub enabled: bool,
    pub port: i64,
    #[serde(rename = "agentInput")]
    pub agent_input: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CaptureSettings {
    pub enabled: bool,
    pub hotkey: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Settings {
    pub appearance: Appearance,
    pub advanced: AdvancedSettings,
    pub git: GitSettings,
    pub ade: AdeSettings,
    pub mobile: MobileSettings,
    pub capture: CaptureSettings,
    pub agent: AgentSettings,
    pub data: DataSettings,
    pub cache: CacheSettings,
    pub api: ApiSettings,
    #[serde(rename = "dbMcp")]
    pub db_mcp: DbMcpSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdvancedPatch {
    #[serde(rename = "gitLogLevel", skip_serializing_if = "Option::is_none")]
    pub git_log_level: Option<String>,
    #[serde(rename = "notifyPrompts", skip_serializing_if = "Option::is_none")]
    pub notify_prompts: Option<bool>,
    #[serde(rename = "opLogRetentionDays", skip_serializing_if = "Option::is_none")]
    pub op_log_retention_days: Option<i64>,
    #[serde(rename = "expensiveQueryRows", skip_serializing_if = "Option::is_none")]
    pub expensive_query_rows: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AppearancePatch {
    #[serde(rename = "fontFamily", skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(rename = "fontSize", skip_serializing_if = "Option::is_none")]
    pub font_size: Option<i64>,
    #[serde(rename = "rowDensity", skip_serializing_if = "Option::is_none")]
    pub row_density: Option<String>,
    #[serde(rename = "wordWrap", skip_serializing_if = "Option::is_none")]
    pub word_wrap: Option<bool>,
    #[serde(rename = "rowColoring", skip_serializing_if = "Option::is_none")]
    pub row_coloring: Option<bool>,
    #[serde(rename = "inlineBlame", skip_serializing_if = "Option::is_none")]
    pub inline_blame: Option<bool>,
    #[serde(rename = "dateFormat", skip_serializing_if = "Option::is_none")]
    pub date_format: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitPatch {
    #[serde(rename = "protectedBranches", skip_serializing_if = "Option::is_none")]
    pub protected_branches: Option<Vec<String>>,
    #[serde(
        rename = "fetchAutoIntervalMinutes",
        skip_serializing_if = "Option::is_none"
    )]
    pub fetch_auto_interval_minutes: Option<i64>,
    #[serde(rename = "gitPath", skip_serializing_if = "Option::is_none")]
    pub git_path: Option<String>,
    #[serde(rename = "graphFontSize", skip_serializing_if = "Option::is_none")]
    pub graph_font_size: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdePatch {
    #[serde(rename = "historyDays", skip_serializing_if = "Option::is_none")]
    pub history_days: Option<i64>,
    #[serde(rename = "offDays", skip_serializing_if = "Option::is_none")]
    pub off_days: Option<Vec<String>>,
    #[serde(rename = "workWeekendDays", skip_serializing_if = "Option::is_none")]
    pub work_weekend_days: Option<Vec<String>>,
    #[serde(rename = "workdayHours", skip_serializing_if = "Option::is_none")]
    pub workday_hours: Option<f64>,
    #[serde(rename = "spanDayShare", skip_serializing_if = "Option::is_none")]
    pub span_day_share: Option<f64>,
    #[serde(
        rename = "headlessSettingSources",
        skip_serializing_if = "Option::is_none"
    )]
    pub headless_setting_sources: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AgentPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hermetic: Option<bool>,
    #[serde(
        rename = "keepAwakeWithAgents",
        skip_serializing_if = "Option::is_none"
    )]
    pub keep_awake_with_agents: Option<bool>,
    #[serde(rename = "notifyEnabled", skip_serializing_if = "Option::is_none")]
    pub notify_enabled: Option<bool>,
    #[serde(rename = "notifyOnFinished", skip_serializing_if = "Option::is_none")]
    pub notify_on_finished: Option<bool>,
    #[serde(rename = "notifyOnNeedsInput", skip_serializing_if = "Option::is_none")]
    pub notify_on_needs_input: Option<bool>,
    #[serde(rename = "notifyOnRunEnded", skip_serializing_if = "Option::is_none")]
    pub notify_on_run_ended: Option<bool>,
    #[serde(
        rename = "notifyIncludeMessage",
        skip_serializing_if = "Option::is_none"
    )]
    pub notify_include_message: Option<bool>,
    #[serde(rename = "usageEnabled", skip_serializing_if = "Option::is_none")]
    pub usage_enabled: Option<bool>,
    #[serde(rename = "stopGate", skip_serializing_if = "Option::is_none")]
    pub stop_gate: Option<bool>,
    #[serde(rename = "confirmTaskCreate", skip_serializing_if = "Option::is_none")]
    pub confirm_task_create: Option<bool>,
    #[serde(rename = "stepAgentsSpawn", skip_serializing_if = "Option::is_none")]
    pub step_agents_spawn: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobilePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<i64>,
    #[serde(rename = "agentInput", skip_serializing_if = "Option::is_none")]
    pub agent_input: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CapturePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<AppearancePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advanced: Option<AdvancedPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git: Option<GitPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ade: Option<AdePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile: Option<MobilePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture: Option<CapturePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DataPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<CachePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api: Option<ApiPatch>,
    #[serde(rename = "dbMcp", skip_serializing_if = "Option::is_none")]
    pub db_mcp: Option<DbMcpPatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabRecord {
    pub id: String,
    #[serde(
        rename = "connectionId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub connection_id: Option<String>,
    pub path: String,
    pub kind: String,
    pub state: Json,
    pub order: i64,
    pub active: bool,
    #[serde(rename = "workspaceId", deserialize_with = "crate::required")]
    pub workspace_id: Option<String>,
}
