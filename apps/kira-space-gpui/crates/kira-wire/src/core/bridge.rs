use crate::adewire;
use crate::agentcfg;
use crate::agentctx;
use crate::agentport;
use crate::agentsvc;
use crate::agentusage;
use crate::approvals;
use crate::clisetup;
use crate::codeworkspace;
use crate::configfs;
use crate::configsync;
use crate::docker;
use crate::filehandlers;
use crate::filesearch;
use crate::gitclient;
use crate::githost;
use crate::gitpreflight;
use crate::gitreview;
use crate::gitrpc;
use crate::gitsession;
use crate::hosts;
use crate::livework;
use crate::llmprompts;
use crate::mobileterm;
use crate::model;
use crate::openedfiles;
use crate::oplog;
use crate::porcelain;
use crate::prompts;
use crate::proof;
use crate::repocfg;
use crate::scriptruns;
use crate::scripts;
use crate::sessionrestore;
use crate::shell;
use crate::terminal;
use crate::windowsvc;
use crate::{Empty, Method, NoArgs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFileArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub path: String,
    #[serde(rename = "ifStat", skip_serializing_if = "Option::is_none")]
    pub if_stat: Option<codeworkspace::FileStat>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFileWriteArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub path: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFileBlameArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub path: String,
    pub line: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFilesSearchArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub query: String,
    pub regex: bool,
    #[serde(rename = "caseSensitive")]
    pub case_sensitive: bool,
    #[serde(rename = "wholeWord")]
    pub whole_word: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdeTaskLaunchers {
    pub reveal: String,
    pub editor: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFilesDirArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub dir: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdeTaskFilesFindArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    pub query: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdeTaskFileDir {
    #[serde(deserialize_with = "crate::null_default")]
    pub entries: Vec<codeworkspace::FileEntry>,
    pub truncated: bool,
    pub root: String,
    pub main: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdeTaskFileStatus {
    #[serde(deserialize_with = "crate::null_default")]
    pub status: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReportFocusArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub focused: bool,
    pub module: String,
    #[serde(rename = "activeTerminalId")]
    pub active_terminal_id: String,
    #[serde(rename = "adeTaskId")]
    pub ade_task_id: String,
    #[serde(rename = "activeScriptRunId")]
    pub active_script_run_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentSessionWire {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cwd: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentSessionsEvent {
    #[serde(deserialize_with = "crate::null_default")]
    pub sessions: Vec<AgentSessionWire>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AppInfo {
    #[serde(rename = "appVersion")]
    pub app_version: String,
    pub go: String,
    #[serde(rename = "kiraHome")]
    pub kira_home: String,
    #[serde(rename = "repoUrl")]
    pub repo_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CaptureItem {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub truncated: bool,
    pub label: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CaptureWindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CaptureConfirmArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(rename = "itemId")]
    pub item_id: String,
    pub title: String,
    pub day: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CaptureResult {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub notice: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ToolsArgs {
    pub refresh: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ToolStatus {
    pub kind: String,
    pub path: String,
    pub version: String,
    pub account: String,
    pub site: String,
    pub reason: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub probed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Tool {
    pub kind: String,
    pub provider: String,
    pub label: String,
    pub cli: String,
    pub setup: clisetup::Setup,
    pub status: ToolStatus,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ToolsResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub tools: Vec<Tool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceIdArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceImportArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceRenameArgs {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceSetColorArgs {
    pub id: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceSetHiddenArgs {
    pub id: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceReorderArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceReadFileArgs {
    pub id: String,
    pub path: String,
    #[serde(rename = "ifStat", skip_serializing_if = "Option::is_none")]
    pub if_stat: Option<codeworkspace::FileStat>,
    #[serde(rename = "ifHeadOid", skip_serializing_if = "String::is_empty")]
    pub if_head_oid: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeRepoHeadsArgs {
    #[serde(
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeRepoHead {
    pub id: String,
    #[serde(deserialize_with = "crate::required")]
    pub head: Option<gitclient::HeadState>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeRepoWorktreeLink {
    pub id: String,
    #[serde(rename = "parentId")]
    pub parent_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CodeWorkspaceWriteFileArgs {
    pub id: String,
    pub path: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeWorkspaceWriteResult {
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeSearchEventErr {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeSearchEvent {
    #[serde(rename = "searchId")]
    pub search_id: String,
    pub seq: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<filesearch::FileMatches>,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<filesearch::Stats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CodeSearchEventErr>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CodeWorkspaceSearchHandle {
    #[serde(rename = "searchId")]
    pub search_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncSetRepoArgs {
    pub url: String,
    pub branch: String,
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncMinutesArgs {
    pub minutes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncModeArgs {
    pub module: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncDeactivateArgs {
    pub module: String,
    pub unit: String,
    pub off: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncFetchArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncApplyArgs {
    pub token: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub choices: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncDismissArgs {
    pub sha: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncRepoArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ConfigSyncWindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RevealTerminalEvent {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RevealTaskEvent {
    #[serde(rename = "taskId")]
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RevealScriptRunEvent {
    #[serde(rename = "runId")]
    pub run_id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PromptRevealEvent {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LlmPromptsChangedEvent {
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FilesChooseSaveArgs {
    #[serde(rename = "defaultName")]
    pub default_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FilesChooseSaveResult {
    pub canceled: bool,
    #[serde(rename = "filePath", deserialize_with = "crate::required")]
    pub file_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileFilter {
    pub name: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FilesChooseOpenArgs {
    #[serde(
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub filters: Vec<FileFilter>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChosenFile {
    pub path: String,
    pub name: String,
    pub size: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FilesChooseOpenManyResult {
    pub canceled: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<ChosenFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FilesChooseOpenResult {
    pub canceled: bool,
    #[serde(deserialize_with = "crate::required")]
    pub file: Option<ChosenFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FilesChooseFolderArgs {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FilesChooseFolderResult {
    pub canceled: bool,
    #[serde(deserialize_with = "crate::required")]
    pub path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GitCredentialPrompt {
    #[serde(rename = "requestId")]
    pub request_id: String,
    pub source: String,
    #[serde(rename = "repoLabel")]
    pub repo_label: String,
    pub prompt: String,
    pub masked: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitCredentialProvideArgs {
    #[serde(rename = "requestId")]
    pub request_id: String,
    pub secret: Option<String>,
}

impl std::fmt::Debug for GitCredentialProvideArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitCredentialProvideArgs")
            .field("request_id", &self.request_id)
            .field("secret", &self.secret.as_ref().map(|_| ".."))
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenChangeRequestUrlArgs {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitAppInitArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRepoOpenArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RepoOpenParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRepoCloseArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RepoCloseParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitStatusGetArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::StatusGetParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRefsListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RefsListParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitCommitDetailArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::CommitDetailParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitCommitFileDiffArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::CommitFileDiffParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitWorkingDetailArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::WorkingDetailParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitFileReadArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::FileReadParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitFileGoToTargetArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::FileGoToTargetParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitBlameLineArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::BlameLineParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitSearchRunArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::SearchRunParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRepoSettingsGetArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RepoSettingsGetParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRepoSettingsSetArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RepoSettingsSetParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitGraphStatusArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::GraphStatusParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitGraphLoadMoreArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::GraphLoadMoreParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitGraphRefreshArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::GraphRefreshParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitGraphReportFailureArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::GraphReportFailureParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitResetWindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewResolveBaseArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewResolveBaseParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewFilesArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewFilesParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewRemovedListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewRemovedListParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewRemovedDismissArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewRemovedDismissParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewFileDiffArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewFileDiffParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewSnapshotArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewSnapshotParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewMarkArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewMarkParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewMarkManyArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewMarkManyParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentAddArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentAddParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentListParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentRemoveArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentRemoveParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentSetStateArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentSetStateParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentReplyArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentReplyParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentEditArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentEditParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentClearArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentClearParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitReviewCommentExportArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ReviewCommentExportParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitCommitResolveChangeRequestsArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::CommitResolveChangeRequestsParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitBranchResolveChangeRequestArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::BranchResolveChangeRequestParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitBranchChangeRequestIndexArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::BranchChangeRequestIndexParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitBranchSyncChangeRequestsArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::BranchSyncChangeRequestsParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitGitHostInfoArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::GitHostInfoParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitChangeRequestBrowserUrlArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ChangeRequestBrowserUrlParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitChangeRequestReviewStateArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ChangeRequestReviewStateParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitChangeRequestSubmitReviewArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ChangeRequestSubmitReviewParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitChangeRequestCommentArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ChangeRequestCommentParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitChangeRequestLineCommentArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::ChangeRequestLineCommentParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitPreflightCheckoutArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::PreflightCheckoutParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitStashListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::StashListParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitStashShowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::StashShowParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitPreflightStashBranchArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::PreflightStashBranchParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitOpRunArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::OpRunParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRemotePullPreflightArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RemotePullPreflightParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRemotePushPreflightArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RemotePushPreflightParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRemoteRunArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RemoteRunParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitRemoteCancelArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::RemoteCancelParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitWorktreeListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::WorktreeListParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitPreflightWorktreeAddArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::PreflightWorktreeAddParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct GitPreflightWorktreeRemoveArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: gitrpc::PreflightWorktreeRemoveParams,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HostView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub image: hosts::ImageSpec,
    #[serde(rename = "seedDepth", deserialize_with = "crate::required")]
    pub seed_depth: Option<i64>,
    pub state: String,
    pub reason: String,
    #[serde(rename = "runnerVersion")]
    pub runner_version: String,
    #[serde(rename = "recreatePending")]
    pub recreate_pending: bool,
    pub remote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HostOpView {
    #[serde(rename = "opId")]
    pub op_id: u64,
    pub op: String,
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub branch: String,
    pub state: String,
    pub reason: String,
    pub replayed: bool,
    #[serde(rename = "createdMs")]
    pub created_ms: i64,
    #[serde(rename = "doneMs")]
    pub done_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct HostFieldsArgs {
    pub name: String,
    pub image: hosts::ImageSpec,
    #[serde(rename = "seedDepth")]
    pub seed_depth: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UpdateHostArgs {
    pub id: String,
    pub name: String,
    pub image: hosts::ImageSpec,
    #[serde(rename = "seedDepth")]
    pub seed_depth: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct HostIdArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct KeepAwakeStatus {
    pub manual: bool,
    pub supported: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct KeepAwakeSetManualArgs {
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LayoutSetArgs {
    pub patch: model::LayoutPatch,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LifecycleSetUnsavedArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LifecycleWindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LifecycleFlushedArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LifecycleWindowFlushedArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LifecycleConfirmQuitArgs {
    pub work: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LinkOpenExternalArgs {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobileNetwork {
    pub interface: String,
    pub address: String,
    pub subnet: String,
    #[serde(rename = "routerIp")]
    pub router_ip: String,
    #[serde(rename = "routerMac")]
    pub router_mac: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobileStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: i64,
    #[serde(rename = "appUrl")]
    pub app_url: String,
    #[serde(rename = "agentInput")]
    pub agent_input: bool,
    pub error: String,
    #[serde(rename = "stopReason")]
    pub stop_reason: String,
    #[serde(rename = "stopDetail")]
    pub stop_detail: String,
    #[serde(deserialize_with = "crate::required")]
    pub current: Option<MobileNetwork>,
    #[serde(deserialize_with = "crate::required")]
    pub trusted: Option<MobileNetwork>,
    #[serde(rename = "trustedAt")]
    pub trusted_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobilePairingRequest {
    #[serde(rename = "requestId")]
    pub request_id: String,
    #[serde(rename = "clientId")]
    pub client_id: String,
    pub label: String,
    pub code: String,
    #[serde(rename = "remoteIp")]
    pub remote_ip: String,
    #[serde(rename = "userAgent")]
    pub user_agent: String,
    #[serde(rename = "expiresAtMs")]
    pub expires_at_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobilePairingSnapshot {
    #[serde(deserialize_with = "crate::required")]
    pub pending: Option<MobilePairingRequest>,
    pub queued: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct MobilePairingActionResult {
    pub result: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileLaunchOpenedArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileSetEnabledArgs {
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileSetAgentInputArgs {
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileDevicePermissionsArgs {
    pub id: String,
    pub write: bool,
    #[serde(rename = "agentInput")]
    pub agent_input: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileReclaimArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cols: i64,
    pub rows: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileSetPortArgs {
    pub port: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MobileIdArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesTerminalResolveArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "fallbackCwd")]
    pub fallback_cwd: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpenedFilesTerminalResolveResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesTerminalOpenArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "fallbackCwd")]
    pub fallback_cwd: String,
    pub path: String,
    pub line: i64,
    pub col: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesPendingArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesReadArgs {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesWriteArgs {
    pub path: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenedFilesWindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpsRecentArgs {
    pub limit: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpsCancelArgs {
    #[serde(rename = "opId")]
    pub op_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofSessionArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofRevArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub rev: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofStepArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub rev: i64,
    pub ordinal: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofSetViewStateArgs {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub rev: i64,
    pub ordinal: i64,
    pub state: proof::ViewState,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofOpenArgs {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub slug: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofOpenResult {
    pub key: String,
    pub opened: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofWindowKeyArgs {
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofWindowTarget {
    #[serde(rename = "sessionId", deserialize_with = "crate::required")]
    pub session_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofShotClipboard {
    #[serde(rename = "multiImage")]
    pub multi_image: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofShotClipResult {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofAddShotClipArgs {
    #[serde(rename = "clipId")]
    pub clip_id: String,
    pub filename: String,
    #[serde(rename = "pngBase64")]
    pub png_base64: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofShotClipArgs {
    #[serde(rename = "clipId")]
    pub clip_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofCommitShotClipResult {
    pub count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofShotLocation {
    pub path: String,
    pub custom: bool,
    pub exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofChooseShotLocationResult {
    pub canceled: bool,
    pub location: ProofShotLocation,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofOpenShotFolderArgs {
    #[serde(rename = "sessionName")]
    pub session_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofShotFolderResult {
    pub id: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofSavePngToArgs {
    #[serde(rename = "folderId")]
    pub folder_id: String,
    pub filename: String,
    #[serde(rename = "pngBase64")]
    pub png_base64: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProofSavePngToResult {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ProofShotFolderArgs {
    #[serde(rename = "folderId")]
    pub folder_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabTerminal {
    pub snapshot: String,
    pub cols: i64,
    pub rows: i64,
    pub status: String,
    #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
    pub shell: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewAgentMove {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub terminal: Option<TabTerminal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenReviewWindowArgs {
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub agent: Option<ReviewAgentMove>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewWindowResult {
    pub opened: bool,
    #[serde(rename = "agentMoved")]
    pub agent_moved: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ReviewAgentArrival {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TabTerminal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReturnReviewAgentArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub terminal: Option<TabTerminal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SettingsSetArgs {
    pub patch: model::SettingsPatch,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TabsListArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TabsSaveArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub tabs: Vec<model::TabRecord>,
    /// Open tabs the window keeps out of storage: their rows go, they are not closed.
    #[serde(
        rename = "privateIds",
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::null_default"
    )]
    pub private_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TabDrop {
    #[serde(rename = "clientX")]
    pub client_x: f64,
    #[serde(rename = "clientY")]
    pub client_y: f64,
    #[serde(rename = "grabX")]
    pub grab_x: f64,
    #[serde(rename = "grabY")]
    pub grab_y: f64,
    #[serde(rename = "innerWidth")]
    pub inner_width: f64,
    #[serde(rename = "innerHeight")]
    pub inner_height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabInbound {
    pub tab: model::TabRecord,
    pub incognito: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TabTerminal>,
    pub focus: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TabsMoveArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub tabs: Vec<TabInbound>,
    pub target: String,
    #[serde(rename = "newWindow")]
    pub new_window: bool,
    pub drop: Option<TabDrop>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabsMoveResult {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub created: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabWindowTarget {
    pub key: String,
    pub number: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct TabCaps {
    #[serde(rename = "dragOut")]
    pub drag_out: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct UpdateStatus {
    #[serde(rename = "updateAvailable")]
    pub update_available: bool,
    #[serde(rename = "currentVersion")]
    pub current_version: String,
    #[serde(rename = "targetVersion")]
    pub target_version: String,
    #[serde(rename = "newestVersion")]
    pub newest_version: String,
    #[serde(rename = "installLogPath")]
    pub install_log_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WindowOpenLaunchEvent {
    pub launch: adewire::Launch,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WorkHostArgs {
    pub host: String,
}

pub const ADE_TASK_SERVICE_ACK_SANDBOX_DENIAL: Method<(adewire::AckSandboxDenialArgs,), ()> =
    Method::new("AdeTaskService.AckSandboxDenial");
pub const ADE_TASK_SERVICE_ADD_EXISTING_BRANCH: Method<
    (adewire::AddExistingBranchArgs,),
    adewire::AddExistingBranchResult,
> = Method::new("AdeTaskService.AddExistingBranch");
pub const ADE_TASK_SERVICE_ADD_FOLDER: Method<(adewire::FolderArgs,), adewire::FolderImportResult> =
    Method::new("AdeTaskService.AddFolder");
pub const ADE_TASK_SERVICE_ADD_HOST_LINK: Method<
    (adewire::HostLinkArgs,),
    adewire::AddExistingBranchResult,
> = Method::new("AdeTaskService.AddHostLink");
pub const ADE_TASK_SERVICE_ADD_LINK: Method<(adewire::AddLinkArgs,), adewire::LinkResult> =
    Method::new("AdeTaskService.AddLink");
pub const ADE_TASK_SERVICE_ADD_NOTE: Method<(adewire::AddNoteArgs,), adewire::Handover> =
    Method::new("AdeTaskService.AddNote");
pub const ADE_TASK_SERVICE_ADD_TASK_REPO: Method<(adewire::AddTaskRepoArgs,), adewire::Branch> =
    Method::new("AdeTaskService.AddTaskRepo");
pub const ADE_TASK_SERVICE_ARCHIVE_RISK: Method<(adewire::TaskArgs,), adewire::ArchiveRisk> =
    Method::new("AdeTaskService.ArchiveRisk");
pub const ADE_TASK_SERVICE_ARCHIVE_TASK: Method<(adewire::ArchiveTaskArgs,), ()> =
    Method::new("AdeTaskService.ArchiveTask");
pub const ADE_TASK_SERVICE_ARCHIVED_TASK: Method<(adewire::TaskArgs,), adewire::ArchivedTask> =
    Method::new("AdeTaskService.ArchivedTask");
pub const ADE_TASK_SERVICE_ARTIFACTS: Method<(adewire::TaskArgs,), adewire::ArtifactsResult> =
    Method::new("AdeTaskService.Artifacts");
pub const ADE_TASK_SERVICE_ASK_ORCHESTRATOR: Method<(adewire::AskArgs,), adewire::AskResult> =
    Method::new("AdeTaskService.AskOrchestrator");
pub const ADE_TASK_SERVICE_ATTACH_WORKTREE: Method<(adewire::AttachWorktreeArgs,), ()> =
    Method::new("AdeTaskService.AttachWorktree");
pub const ADE_TASK_SERVICE_BEGIN_MERGE: Method<(adewire::BeginMergeArgs,), ()> =
    Method::new("AdeTaskService.BeginMerge");
pub const ADE_TASK_SERVICE_BOARD: Method<NoArgs, adewire::Board> =
    Method::new("AdeTaskService.Board");
pub const ADE_TASK_SERVICE_CANDIDATE_BRANCHES: Method<
    (adewire::CandidateBranchesArgs,),
    adewire::CandidateBranchesResult,
> = Method::new("AdeTaskService.CandidateBranches");
pub const ADE_TASK_SERVICE_CAPTURE_TASK: Method<(adewire::CaptureTaskArgs,), adewire::Task> =
    Method::new("AdeTaskService.CaptureTask");
pub const ADE_TASK_SERVICE_CHANGE_REQUESTS: Method<NoArgs, adewire::ChangeRequestsResult> =
    Method::new("AdeTaskService.ChangeRequests");
pub const ADE_TASK_SERVICE_CLOSE_SESSION: Method<(adewire::CloseSessionArgs,), ()> =
    Method::new("AdeTaskService.CloseSession");
pub const ADE_TASK_SERVICE_CREATE_TASK: Method<(adewire::CreateTaskArgs,), adewire::Task> =
    Method::new("AdeTaskService.CreateTask");
pub const ADE_TASK_SERVICE_DB_AUDIT: Method<(adewire::DbAuditArgs,), adewire::DbAuditResult> =
    Method::new("AdeTaskService.DbAudit");
pub const ADE_TASK_SERVICE_DETAILS_FOLDER: Method<(adewire::TaskArgs,), adewire::DetailsFolder> =
    Method::new("AdeTaskService.DetailsFolder");
pub const ADE_TASK_SERVICE_DISMISS_FOUND_LINK: Method<(adewire::DismissFoundLinkArgs,), ()> =
    Method::new("AdeTaskService.DismissFoundLink");
pub const ADE_TASK_SERVICE_DISMISS_PANEL_EDITS: Method<(adewire::TaskArgs,), ()> =
    Method::new("AdeTaskService.DismissPanelEdits");
pub const ADE_TASK_SERVICE_EDIT_LINK: Method<(adewire::EditLinkArgs,), adewire::LinkResult> =
    Method::new("AdeTaskService.EditLink");
pub const ADE_TASK_SERVICE_END_MERGE: Method<(adewire::BranchArgs,), ()> =
    Method::new("AdeTaskService.EndMerge");
pub const ADE_TASK_SERVICE_FILES_WINDOW_TARGET: Method<
    (adewire::WindowKeyArgs,),
    Option<adewire::TaskFilesWindowTarget>,
> = Method::new("AdeTaskService.FilesWindowTarget");
pub const ADE_TASK_SERVICE_FOCUS_SESSION: Method<(adewire::FocusSessionArgs,), bool> =
    Method::new("AdeTaskService.FocusSession");
pub const ADE_TASK_SERVICE_FORCE_PUSH: Method<(adewire::BranchArgs,), adewire::ForcePushResult> =
    Method::new("AdeTaskService.ForcePush");
pub const ADE_TASK_SERVICE_FORWARD_PANEL_EDITS: Method<
    (adewire::TaskArgs,),
    adewire::PanelForwardResult,
> = Method::new("AdeTaskService.ForwardPanelEdits");
pub const ADE_TASK_SERVICE_FORWARD_REVIEW_COMMENTS: Method<
    (adewire::ForwardReviewArgs,),
    adewire::ForwardReviewResult,
> = Method::new("AdeTaskService.ForwardReviewComments");
pub const ADE_TASK_SERVICE_HANDOVERS: Method<(adewire::TaskArgs,), adewire::HandoversResult> =
    Method::new("AdeTaskService.Handovers");
pub const ADE_TASK_SERVICE_HISTORY: Method<NoArgs, adewire::HistoryResult> =
    Method::new("AdeTaskService.History");
pub const ADE_TASK_SERVICE_HOST_PROVIDERS: Method<NoArgs, githost::Providers> =
    Method::new("AdeTaskService.HostProviders");
pub const ADE_TASK_SERVICE_IMPORT_PLAYBOOK: Method<
    (adewire::ImportPlaybookArgs,),
    adewire::PlaybookEntry,
> = Method::new("AdeTaskService.ImportPlaybook");
pub const ADE_TASK_SERVICE_MARK_SESSION_SEEN: Method<(adewire::MarkSessionSeenArgs,), bool> =
    Method::new("AdeTaskService.MarkSessionSeen");
pub const ADE_TASK_SERVICE_NEW_PLAYBOOK: Method<
    (adewire::NewPlaybookArgs,),
    adewire::PlaybookEntry,
> = Method::new("AdeTaskService.NewPlaybook");
pub const ADE_TASK_SERVICE_OPEN_FILES_WINDOW: Method<(adewire::FilesWindowArgs,), bool> =
    Method::new("AdeTaskService.OpenFilesWindow");
pub const ADE_TASK_SERVICE_OPEN_REVIEW_WINDOW: Method<(OpenReviewWindowArgs,), ReviewWindowResult> =
    Method::new("AdeTaskService.OpenReviewWindow");
pub const ADE_TASK_SERVICE_PANEL_FORWARD: Method<(adewire::TaskArgs,), adewire::PanelForward> =
    Method::new("AdeTaskService.PanelForward");
pub const ADE_TASK_SERVICE_PLAYBOOK_TEXT: Method<(adewire::FileNameArgs,), adewire::PlaybookText> =
    Method::new("AdeTaskService.PlaybookText");
pub const ADE_TASK_SERVICE_READ_LINK_TEXT: Method<(adewire::LinkTextArgs,), adewire::LinkReading> =
    Method::new("AdeTaskService.ReadLinkText");
pub const ADE_TASK_SERVICE_READ_LOG: Method<(adewire::ReadLogArgs,), adewire::LogPage> =
    Method::new("AdeTaskService.ReadLog");
pub const ADE_TASK_SERVICE_REBASE_PREVIEW: Method<(adewire::OntoArgs,), adewire::RebasePreview> =
    Method::new("AdeTaskService.RebasePreview");
pub const ADE_TASK_SERVICE_RECORD_MERGE: Method<(adewire::RecordMergeArgs,), ()> =
    Method::new("AdeTaskService.RecordMerge");
pub const ADE_TASK_SERVICE_REFRESH: Method<(adewire::RefreshArgs,), adewire::RefreshResult> =
    Method::new("AdeTaskService.Refresh");
pub const ADE_TASK_SERVICE_REMOVE_ARTIFACT: Method<(adewire::RemoveArtifactArgs,), ()> =
    Method::new("AdeTaskService.RemoveArtifact");
pub const ADE_TASK_SERVICE_REMOVE_FOLDER: Method<(adewire::PathArgs,), ()> =
    Method::new("AdeTaskService.RemoveFolder");
pub const ADE_TASK_SERVICE_REMOVE_TASK_BRANCH: Method<(adewire::RemoveTaskRowArgs,), ()> =
    Method::new("AdeTaskService.RemoveTaskBranch");
pub const ADE_TASK_SERVICE_REMOVE_TASK_REPO: Method<(adewire::RemoveTaskRowArgs,), ()> =
    Method::new("AdeTaskService.RemoveTaskRepo");
pub const ADE_TASK_SERVICE_REPO_BRANCHES: Method<
    (adewire::RepoBranchesArgs,),
    adewire::RepoBranches,
> = Method::new("AdeTaskService.RepoBranches");
pub const ADE_TASK_SERVICE_REPOS: Method<NoArgs, adewire::ReposResult> =
    Method::new("AdeTaskService.Repos");
pub const ADE_TASK_SERVICE_REQUIRED_SERVICES: Method<
    (adewire::TaskArgs,),
    adewire::RequiredServices,
> = Method::new("AdeTaskService.RequiredServices");
pub const ADE_TASK_SERVICE_RESOLVE_HOST_LINK: Method<
    (adewire::HostLinkArgs,),
    adewire::HostLinkTarget,
> = Method::new("AdeTaskService.ResolveHostLink");
pub const ADE_TASK_SERVICE_RESTART_SESSION: Method<
    (adewire::RestartSessionArgs,),
    adewire::Launch,
> = Method::new("AdeTaskService.RestartSession");
pub const ADE_TASK_SERVICE_RESTORE_TASK: Method<(adewire::TaskArgs,), adewire::Task> =
    Method::new("AdeTaskService.RestoreTask");
pub const ADE_TASK_SERVICE_RETRY_SETUP: Method<(adewire::BranchArgs,), ()> =
    Method::new("AdeTaskService.RetrySetup");
pub const ADE_TASK_SERVICE_RETURN_REVIEW_AGENT: Method<(ReturnReviewAgentArgs,), ()> =
    Method::new("AdeTaskService.ReturnReviewAgent");
pub const ADE_TASK_SERVICE_REVIEW_AGENT_TAKE: Method<
    (adewire::WindowKeyArgs,),
    Option<ReviewAgentArrival>,
> = Method::new("AdeTaskService.ReviewAgentTake");
pub const ADE_TASK_SERVICE_REVIEW_FETCH: Method<
    (adewire::BranchArgs,),
    adewire::ReviewFetchResult,
> = Method::new("AdeTaskService.ReviewFetch");
pub const ADE_TASK_SERVICE_REVIEW_FORWARD_TEXT: Method<
    (adewire::BranchArgs,),
    adewire::ReviewForwardText,
> = Method::new("AdeTaskService.ReviewForwardText");
pub const ADE_TASK_SERVICE_REVIEW_SYNC: Method<(adewire::BranchArgs,), adewire::ReviewSync> =
    Method::new("AdeTaskService.ReviewSync");
pub const ADE_TASK_SERVICE_REVIEW_UPDATE_LOCAL: Method<
    (adewire::ReviewUpdateLocalArgs,),
    adewire::ReviewSync,
> = Method::new("AdeTaskService.ReviewUpdateLocal");
pub const ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET: Method<
    (adewire::WindowKeyArgs,),
    Option<adewire::ReviewWindowTarget>,
> = Method::new("AdeTaskService.ReviewWindowTarget");
pub const ADE_TASK_SERVICE_REVIEW_WORKING: Method<(adewire::BranchArgs,), adewire::ReviewWorking> =
    Method::new("AdeTaskService.ReviewWorking");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_COMMENT_ADD: Method<
    (adewire::ReviewWorkingCommentAddArgs,),
    gitsession::CommentEntry,
> = Method::new("AdeTaskService.ReviewWorkingCommentAdd");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_COMMENTS: Method<
    (adewire::BranchArgs,),
    adewire::ReviewWorkingCommentsResult,
> = Method::new("AdeTaskService.ReviewWorkingComments");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_DIFF: Method<
    (adewire::ReviewWorkingDiffArgs,),
    codeworkspace::DiffContent,
> = Method::new("AdeTaskService.ReviewWorkingDiff");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_FILE: Method<
    (adewire::ReviewWorkingDiffArgs,),
    adewire::ReviewWorkingFileReview,
> = Method::new("AdeTaskService.ReviewWorkingFile");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_MARK: Method<
    (adewire::ReviewWorkingMarkArgs,),
    adewire::ReviewWorkingMarkResult,
> = Method::new("AdeTaskService.ReviewWorkingMark");
pub const ADE_TASK_SERVICE_REVIEW_WORKING_STAMP: Method<
    (adewire::ReviewWorkingStampArgs,),
    adewire::ReviewWorkingStamp,
> = Method::new("AdeTaskService.ReviewWorkingStamp");
pub const ADE_TASK_SERVICE_SAVE_PLAYBOOK: Method<
    (adewire::SavePlaybookArgs,),
    adewire::PlaybookEntry,
> = Method::new("AdeTaskService.SavePlaybook");
pub const ADE_TASK_SERVICE_SEND: Method<(adewire::SendArgs,), ()> =
    Method::new("AdeTaskService.Send");
pub const ADE_TASK_SERVICE_SESSION_LAST_MESSAGE: Method<
    (adewire::SessionLastMessageArgs,),
    adewire::SessionLastMessageResult,
> = Method::new("AdeTaskService.SessionLastMessage");
pub const ADE_TASK_SERVICE_SESSIONS: Method<NoArgs, adewire::SessionsResult> =
    Method::new("AdeTaskService.Sessions");
pub const ADE_TASK_SERVICE_SET_BRANCH_BASE: Method<(adewire::SetBranchBaseArgs,), ()> =
    Method::new("AdeTaskService.SetBranchBase");
pub const ADE_TASK_SERVICE_SET_BRANCH_TEMP: Method<(adewire::SetBranchTempArgs,), ()> =
    Method::new("AdeTaskService.SetBranchTemp");
pub const ADE_TASK_SERVICE_SET_FOLDER_HIDDEN: Method<
    (adewire::FolderHiddenArgs,),
    adewire::Folder,
> = Method::new("AdeTaskService.SetFolderHidden");
pub const ADE_TASK_SERVICE_SET_FOLDER_WATCH: Method<(adewire::FolderArgs,), adewire::Folder> =
    Method::new("AdeTaskService.SetFolderWatch");
pub const ADE_TASK_SERVICE_SET_PLAN: Method<(adewire::SetPlanArgs,), ()> =
    Method::new("AdeTaskService.SetPlan");
pub const ADE_TASK_SERVICE_SET_QUEUED_AFTER: Method<(adewire::SetQueuedAfterArgs,), ()> =
    Method::new("AdeTaskService.SetQueuedAfter");
pub const ADE_TASK_SERVICE_SET_TASK_BRANCH: Method<(adewire::SetTaskBranchArgs,), adewire::Branch> =
    Method::new("AdeTaskService.SetTaskBranch");
pub const ADE_TASK_SERVICE_SHELVE_TASK: Method<(adewire::ShelveTaskArgs,), ()> =
    Method::new("AdeTaskService.ShelveTask");
pub const ADE_TASK_SERVICE_START_AD_HOC: Method<(adewire::StartAdHocArgs,), adewire::Launch> =
    Method::new("AdeTaskService.StartAdHoc");
pub const ADE_TASK_SERVICE_START_BRANCH: Method<(adewire::StartBranchArgs,), adewire::Launch> =
    Method::new("AdeTaskService.StartBranch");
pub const ADE_TASK_SERVICE_START_TASK: Method<(adewire::StartTaskArgs,), adewire::Launch> =
    Method::new("AdeTaskService.StartTask");
pub const ADE_TASK_SERVICE_TAKE_OVER: Method<(adewire::TakeOverArgs,), adewire::Launch> =
    Method::new("AdeTaskService.TakeOver");
pub const ADE_TASK_SERVICE_TASK_FILE_BLAME: Method<(AdeTaskFileBlameArgs,), porcelain::BlameLine> =
    Method::new("AdeTaskService.TaskFileBlame");
pub const ADE_TASK_SERVICE_TASK_FILE_GO_TO_TARGET: Method<
    (adewire::TaskFileGoToTargetArgs,),
    gitsession::GoToTarget,
> = Method::new("AdeTaskService.TaskFileGoToTarget");
pub const ADE_TASK_SERVICE_TASK_FILE_OPEN_IN_EDITOR: Method<(AdeTaskFileArgs,), ()> =
    Method::new("AdeTaskService.TaskFileOpenInEditor");
pub const ADE_TASK_SERVICE_TASK_FILE_READ: Method<(AdeTaskFileArgs,), codeworkspace::FileContent> =
    Method::new("AdeTaskService.TaskFileRead");
pub const ADE_TASK_SERVICE_TASK_FILE_REVEAL: Method<(AdeTaskFileArgs,), ()> =
    Method::new("AdeTaskService.TaskFileReveal");
pub const ADE_TASK_SERVICE_TASK_FILE_WRITE: Method<
    (AdeTaskFileWriteArgs,),
    CodeWorkspaceWriteResult,
> = Method::new("AdeTaskService.TaskFileWrite");
pub const ADE_TASK_SERVICE_TASK_FILES: Method<(AdeTaskFilesDirArgs,), AdeTaskFileDir> =
    Method::new("AdeTaskService.TaskFiles");
pub const ADE_TASK_SERVICE_TASK_FILES_CANCEL_SEARCH: Method<(adewire::BranchArgs,), ()> =
    Method::new("AdeTaskService.TaskFilesCancelSearch");
pub const ADE_TASK_SERVICE_TASK_FILES_CLOSE: Method<(adewire::BranchArgs,), ()> =
    Method::new("AdeTaskService.TaskFilesClose");
pub const ADE_TASK_SERVICE_TASK_FILES_FIND: Method<
    (AdeTaskFilesFindArgs,),
    filesearch::FoundPaths,
> = Method::new("AdeTaskService.TaskFilesFind");
pub const ADE_TASK_SERVICE_TASK_FILES_LAUNCHERS: Method<NoArgs, AdeTaskLaunchers> =
    Method::new("AdeTaskService.TaskFilesLaunchers");
pub const ADE_TASK_SERVICE_TASK_FILES_SEARCH: Method<
    (AdeTaskFilesSearchArgs,),
    CodeWorkspaceSearchHandle,
> = Method::new("AdeTaskService.TaskFilesSearch");
pub const ADE_TASK_SERVICE_TASK_FILES_STATUS: Method<(adewire::BranchArgs,), AdeTaskFileStatus> =
    Method::new("AdeTaskService.TaskFilesStatus");
pub const ADE_TASK_SERVICE_TASK_PROOFS: Method<(adewire::TaskArgs,), adewire::TaskProofsResult> =
    Method::new("AdeTaskService.TaskProofs");
pub const ADE_TASK_SERVICE_TASK_REVIEW_COMMENTS: Method<
    (adewire::TaskArgs,),
    adewire::TaskReviewComments,
> = Method::new("AdeTaskService.TaskReviewComments");
pub const ADE_TASK_SERVICE_TIMELINE: Method<(adewire::TaskArgs,), adewire::TaskTimeline> =
    Method::new("AdeTaskService.Timeline");
pub const ADE_TASK_SERVICE_UPDATE_HANDOVER: Method<(adewire::UpdateHandoverArgs,), ()> =
    Method::new("AdeTaskService.UpdateHandover");
pub const ADE_TASK_SERVICE_UPDATE_TASK: Method<(adewire::UpdateTaskArgs,), adewire::Task> =
    Method::new("AdeTaskService.UpdateTask");
pub const ADE_TASK_SERVICE_UPDATE_TASK_REPO: Method<
    (adewire::UpdateTaskRepoArgs,),
    adewire::Branch,
> = Method::new("AdeTaskService.UpdateTaskRepo");
pub const ADE_TASK_SERVICE_WORKFLOWS: Method<NoArgs, adewire::WorkflowsResult> =
    Method::new("AdeTaskService.Workflows");
pub const AGENT_CONTEXT_SERVICE_GET: Method<NoArgs, agentctx::View> =
    Method::new("AgentContextService.Get");
pub const AGENT_CONTEXT_SERVICE_SAVE: Method<(agentctx::SaveArgs,), agentctx::View> =
    Method::new("AgentContextService.Save");
pub const AGENT_NOTIFY_SERVICE_REPORT_FOCUS: Method<(ReportFocusArgs,), ()> =
    Method::new("AgentNotifyService.ReportFocus");
pub const AGENT_NOTIFY_SERVICE_SEND_TEST: Method<NoArgs, ()> =
    Method::new("AgentNotifyService.SendTest");
pub const AGENT_PORT_SERVICE_BACKUPS: Method<(agentport::BackupsArgs,), Vec<agentport::Backup>> =
    Method::new("AgentPortService.Backups");
pub const AGENT_PORT_SERVICE_CANCEL: Method<(agentport::CancelArgs,), ()> =
    Method::new("AgentPortService.Cancel");
pub const AGENT_PORT_SERVICE_EXPORT_APPLY: Method<
    (agentport::ExportApplyArgs,),
    agentport::PortResult,
> = Method::new("AgentPortService.ExportApply");
pub const AGENT_PORT_SERVICE_EXPORT_PREVIEW: Method<
    (agentport::ExportPreviewArgs,),
    agentport::ExportPreview,
> = Method::new("AgentPortService.ExportPreview");
pub const AGENT_PORT_SERVICE_IMPORT_APPLY: Method<
    (agentport::ImportApplyArgs,),
    agentport::PortResult,
> = Method::new("AgentPortService.ImportApply");
pub const AGENT_PORT_SERVICE_IMPORT_PREVIEW: Method<
    (agentport::ImportPreviewArgs,),
    agentport::ImportPreview,
> = Method::new("AgentPortService.ImportPreview");
pub const AGENT_PORT_SERVICE_LIST: Method<NoArgs, Vec<agentport::PortProvider>> =
    Method::new("AgentPortService.List");
pub const AGENT_PORT_SERVICE_RESTORE: Method<(agentport::RestoreArgs,), agentport::PortResult> =
    Method::new("AgentPortService.Restore");
pub const AGENT_SERVICE_INFO: Method<NoArgs, agentsvc::Info> = Method::new("AgentService.Info");
pub const AGENT_SERVICE_INFO_FOR: Method<(String,), agentsvc::Info> =
    Method::new("AgentService.InfoFor");
pub const AGENT_SERVICE_LIST: Method<NoArgs, Vec<agentsvc::Entry>> =
    Method::new("AgentService.List");
pub const AGENT_SETTINGS_SERVICE_DELETE_SECRET: Method<
    (agentcfg::DeleteSecretArgs,),
    agentcfg::View,
> = Method::new("AgentSettingsService.DeleteSecret");
pub const AGENT_SETTINGS_SERVICE_GET: Method<NoArgs, agentcfg::View> =
    Method::new("AgentSettingsService.Get");
pub const AGENT_SETTINGS_SERVICE_SAVE: Method<(agentcfg::SaveArgs,), agentcfg::View> =
    Method::new("AgentSettingsService.Save");
pub const AGENT_SETTINGS_SERVICE_SET_SECRET: Method<(agentcfg::SetSecretArgs,), agentcfg::View> =
    Method::new("AgentSettingsService.SetSecret");
pub const AGENT_USAGE_SERVICE_GET: Method<NoArgs, agentusage::Snapshot> =
    Method::new("AgentUsageService.Get");

pub const APP_SERVICE_INFO: Method<NoArgs, AppInfo> = Method::new("AppService.Info");
pub const APPROVALS_SERVICE_ANSWER: Method<(approvals::AnswerArgs,), Vec<approvals::Result>> =
    Method::new("ApprovalsService.Answer");
pub const APPROVALS_SERVICE_LIST: Method<NoArgs, Vec<approvals::Item>> =
    Method::new("ApprovalsService.List");
pub const CAPTURE_SERVICE_CONFIRM: Method<(CaptureConfirmArgs,), CaptureResult> =
    Method::new("CaptureService.Confirm");
pub const CAPTURE_SERVICE_DISMISS: Method<(CaptureWindowArgs,), ()> =
    Method::new("CaptureService.Dismiss");
pub const CAPTURE_SERVICE_READY: Method<(CaptureWindowArgs,), ()> =
    Method::new("CaptureService.Ready");
pub const CAPTURE_SERVICE_STATUS: Method<NoArgs, shell::HotkeyState> =
    Method::new("CaptureService.Status");
pub const CAPTURE_SERVICE_WINDOW_ITEM: Method<(CaptureWindowArgs,), Option<CaptureItem>> =
    Method::new("CaptureService.WindowItem");
pub const CODE_WORKSPACE_SERVICE_CLOSE_WORKSPACE: Method<(CodeWorkspaceIdArgs,), ()> =
    Method::new("CodeWorkspaceService.CloseWorkspace");
pub const CODE_WORKSPACE_SERVICE_IMPORT_REPO: Method<(CodeWorkspaceImportArgs,), model::CodeRepo> =
    Method::new("CodeWorkspaceService.ImportRepo");
pub const CODE_WORKSPACE_SERVICE_LIST_REPOS: Method<NoArgs, Vec<model::CodeRepo>> =
    Method::new("CodeWorkspaceService.ListRepos");
pub const CODE_WORKSPACE_SERVICE_OPEN_WORKSPACE: Method<(CodeWorkspaceIdArgs,), ()> =
    Method::new("CodeWorkspaceService.OpenWorkspace");
pub const CODE_WORKSPACE_SERVICE_READ_DIFF: Method<
    (CodeWorkspaceReadFileArgs,),
    codeworkspace::DiffContent,
> = Method::new("CodeWorkspaceService.ReadDiff");
pub const CODE_WORKSPACE_SERVICE_READ_FILE: Method<
    (CodeWorkspaceReadFileArgs,),
    codeworkspace::FileContent,
> = Method::new("CodeWorkspaceService.ReadFile");
pub const CODE_WORKSPACE_SERVICE_READ_FILE_FOR_EDIT: Method<
    (CodeWorkspaceReadFileArgs,),
    codeworkspace::EditContent,
> = Method::new("CodeWorkspaceService.ReadFileForEdit");
pub const CODE_WORKSPACE_SERVICE_REMOVE_REPO: Method<(CodeWorkspaceIdArgs,), ()> =
    Method::new("CodeWorkspaceService.RemoveRepo");
pub const CODE_WORKSPACE_SERVICE_RENAME_REPO: Method<(CodeWorkspaceRenameArgs,), model::CodeRepo> =
    Method::new("CodeWorkspaceService.RenameRepo");
pub const CODE_WORKSPACE_SERVICE_REORDER_REPOS: Method<
    (CodeWorkspaceReorderArgs,),
    Vec<model::CodeRepo>,
> = Method::new("CodeWorkspaceService.ReorderRepos");
pub const CODE_WORKSPACE_SERVICE_REPO_HEADS: Method<(CodeRepoHeadsArgs,), Vec<CodeRepoHead>> =
    Method::new("CodeWorkspaceService.RepoHeads");
pub const CODE_WORKSPACE_SERVICE_REPO_WORKTREE_LINKS: Method<NoArgs, Vec<CodeRepoWorktreeLink>> =
    Method::new("CodeWorkspaceService.RepoWorktreeLinks");
pub const CODE_WORKSPACE_SERVICE_SET_REPO_COLOR: Method<
    (CodeWorkspaceSetColorArgs,),
    model::CodeRepo,
> = Method::new("CodeWorkspaceService.SetRepoColor");
pub const CODE_WORKSPACE_SERVICE_SET_REPO_HIDDEN: Method<
    (CodeWorkspaceSetHiddenArgs,),
    model::CodeRepo,
> = Method::new("CodeWorkspaceService.SetRepoHidden");
pub const CODE_WORKSPACE_SERVICE_SHUTDOWN: Method<NoArgs, ()> =
    Method::new("CodeWorkspaceService.Shutdown");
pub const CODE_WORKSPACE_SERVICE_WRITE_FILE: Method<
    (CodeWorkspaceWriteFileArgs,),
    CodeWorkspaceWriteResult,
> = Method::new("CodeWorkspaceService.WriteFile");

pub const CONFIG_SYNC_SERVICE_APPLY: Method<(ConfigSyncApplyArgs,), configsync::ApplyResult> =
    Method::new("ConfigSyncService.Apply");
pub const CONFIG_SYNC_SERVICE_CLOSE_REVIEW: Method<NoArgs, ()> =
    Method::new("ConfigSyncService.CloseReview");
pub const CONFIG_SYNC_SERVICE_DISMISS: Method<(ConfigSyncDismissArgs,), configsync::Status> =
    Method::new("ConfigSyncService.Dismiss");
pub const CONFIG_SYNC_SERVICE_FETCH_NOW: Method<(ConfigSyncFetchArgs,), configsync::Status> =
    Method::new("ConfigSyncService.FetchNow");
pub const CONFIG_SYNC_SERVICE_IS_REVIEW_WINDOW: Method<(ConfigSyncWindowArgs,), bool> =
    Method::new("ConfigSyncService.IsReviewWindow");
pub const CONFIG_SYNC_SERVICE_OPEN_REVIEW: Method<NoArgs, ()> =
    Method::new("ConfigSyncService.OpenReview");
pub const CONFIG_SYNC_SERVICE_PREVIEW: Method<NoArgs, configsync::Preview> =
    Method::new("ConfigSyncService.Preview");
pub const CONFIG_SYNC_SERVICE_REMOVE_REPO: Method<NoArgs, configsync::Status> =
    Method::new("ConfigSyncService.RemoveRepo");
pub const CONFIG_SYNC_SERVICE_REPO_SHARED_TEXT: Method<(ConfigSyncRepoArgs,), String> =
    Method::new("ConfigSyncService.RepoSharedText");
pub const CONFIG_SYNC_SERVICE_SET_DEACTIVATED: Method<
    (ConfigSyncDeactivateArgs,),
    configsync::Status,
> = Method::new("ConfigSyncService.SetDeactivated");
pub const CONFIG_SYNC_SERVICE_SET_FETCH_MINUTES: Method<
    (ConfigSyncMinutesArgs,),
    configsync::Status,
> = Method::new("ConfigSyncService.SetFetchMinutes");
pub const CONFIG_SYNC_SERVICE_SET_MODE: Method<(ConfigSyncModeArgs,), configsync::Status> =
    Method::new("ConfigSyncService.SetMode");
pub const CONFIG_SYNC_SERVICE_SET_REPO: Method<(ConfigSyncSetRepoArgs,), configsync::Status> =
    Method::new("ConfigSyncService.SetRepo");
pub const CONFIG_SYNC_SERVICE_STATUS: Method<NoArgs, configsync::Status> =
    Method::new("ConfigSyncService.Status");

pub const CUSTOM_SCRIPTS_SERVICE_CREATE: Method<(scripts::CreateArgs,), scripts::CustomScript> =
    Method::new("CustomScriptsService.Create");
pub const CUSTOM_SCRIPTS_SERVICE_DELETE: Method<(scripts::DeleteArgs,), ()> =
    Method::new("CustomScriptsService.Delete");
pub const CUSTOM_SCRIPTS_SERVICE_DELETE_COLLECTION: Method<(scripts::DeleteCollectionArgs,), ()> =
    Method::new("CustomScriptsService.DeleteCollection");
pub const CUSTOM_SCRIPTS_SERVICE_FILE: Method<(scripts::FileArgs,), scripts::FileView> =
    Method::new("CustomScriptsService.File");
pub const CUSTOM_SCRIPTS_SERVICE_FORM: Method<(scripts::FormArgs,), configfs::FormResult> =
    Method::new("CustomScriptsService.Form");
pub const CUSTOM_SCRIPTS_SERVICE_LIST: Method<NoArgs, scripts::Snapshot> =
    Method::new("CustomScriptsService.List");
pub const CUSTOM_SCRIPTS_SERVICE_MOVE: Method<(scripts::MoveArgs,), ()> =
    Method::new("CustomScriptsService.Move");
pub const CUSTOM_SCRIPTS_SERVICE_RENAME_COLLECTION: Method<(scripts::RenameCollectionArgs,), ()> =
    Method::new("CustomScriptsService.RenameCollection");
pub const CUSTOM_SCRIPTS_SERVICE_REORDER: Method<(scripts::ReorderArgs,), ()> =
    Method::new("CustomScriptsService.Reorder");
pub const CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS: Method<
    (scripts::ReorderCollectionsArgs,),
    (),
> = Method::new("CustomScriptsService.ReorderCollections");
pub const CUSTOM_SCRIPTS_SERVICE_SAVE_FILE: Method<(scripts::SaveFileArgs,), scripts::FileView> =
    Method::new("CustomScriptsService.SaveFile");
pub const CUSTOM_SCRIPTS_SERVICE_SET_SCHEDULE_TARGET: Method<
    (scripts::SetScheduleTargetArgs,),
    scripts::CustomScript,
> = Method::new("CustomScriptsService.SetScheduleTarget");
pub const CUSTOM_SCRIPTS_SERVICE_SET_SECRETS: Method<
    (scripts::SetSecretsArgs,),
    scripts::CustomScript,
> = Method::new("CustomScriptsService.SetSecrets");

pub const DOCKER_SERVICE_CONTAINER_EDIT_SPEC: Method<(docker::IdArgs,), docker::EditSpec> =
    Method::new("DockerService.ContainerEditSpec");
pub const DOCKER_SERVICE_CONTAINER_SIZE: Method<(docker::IdArgs,), docker::ContainerSize> =
    Method::new("DockerService.ContainerSize");
pub const DOCKER_SERVICE_CONTAINERS: Method<(docker::ListArgs,), Vec<docker::Container>> =
    Method::new("DockerService.Containers");
pub const DOCKER_SERVICE_CONTEXTS: Method<NoArgs, Vec<docker::ContextInfo>> =
    Method::new("DockerService.Contexts");
pub const DOCKER_SERVICE_DISK_USAGE: Method<NoArgs, docker::DiskUsage> =
    Method::new("DockerService.DiskUsage");
pub const DOCKER_SERVICE_EXEC_CLOSE: Method<(docker::ExecCloseArgs,), ()> =
    Method::new("DockerService.ExecClose");
pub const DOCKER_SERVICE_EXEC_OPEN: Method<(docker::ExecOpenArgs,), docker::ExecOpenResult> =
    Method::new("DockerService.ExecOpen");
pub const DOCKER_SERVICE_EXEC_RESIZE: Method<(docker::ExecResizeArgs,), ()> =
    Method::new("DockerService.ExecResize");
pub const DOCKER_SERVICE_EXEC_WRITE: Method<(docker::ExecWriteArgs,), ()> =
    Method::new("DockerService.ExecWrite");
pub const DOCKER_SERVICE_IMAGES: Method<NoArgs, Vec<docker::Image>> =
    Method::new("DockerService.Images");
pub const DOCKER_SERVICE_INSPECT: Method<(docker::InspectArgs,), docker::InspectResult> =
    Method::new("DockerService.Inspect");
pub const DOCKER_SERVICE_INSPECT_CONTAINER: Method<(docker::IdArgs,), docker::ContainerDetail> =
    Method::new("DockerService.InspectContainer");
pub const DOCKER_SERVICE_LOGS_CLOSE: Method<(docker::StreamArgs,), ()> =
    Method::new("DockerService.LogsClose");
pub const DOCKER_SERVICE_LOGS_OPEN: Method<(docker::LogsOpenArgs,), ()> =
    Method::new("DockerService.LogsOpen");
pub const DOCKER_SERVICE_NETWORKS: Method<NoArgs, Vec<docker::Network>> =
    Method::new("DockerService.Networks");
pub const DOCKER_SERVICE_RECREATE_CONTAINER: Method<
    (docker::RecreateArgs,),
    docker::RecreateResult,
> = Method::new("DockerService.RecreateContainer");
pub const DOCKER_SERVICE_RESTART: Method<(docker::IdArgs,), ()> =
    Method::new("DockerService.Restart");
pub const DOCKER_SERVICE_RESTORE_CONTAINERS: Method<(docker::RestoreArgs,), docker::RestoreResult> =
    Method::new("DockerService.RestoreContainers");
pub const DOCKER_SERVICE_RESTORE_DISMISS: Method<(docker::RestoreDismissArgs,), ()> =
    Method::new("DockerService.RestoreDismiss");
pub const DOCKER_SERVICE_RESTORE_STATE: Method<NoArgs, docker::RestoreState> =
    Method::new("DockerService.RestoreState");
pub const DOCKER_SERVICE_START: Method<(docker::IdArgs,), ()> = Method::new("DockerService.Start");
pub const DOCKER_SERVICE_STATS_SUBSCRIBE: Method<(docker::StatsArgs,), ()> =
    Method::new("DockerService.StatsSubscribe");
pub const DOCKER_SERVICE_STATS_UNSUBSCRIBE: Method<(docker::WindowArgs,), ()> =
    Method::new("DockerService.StatsUnsubscribe");
pub const DOCKER_SERVICE_STATUS: Method<(docker::StatusArgs,), docker::Status> =
    Method::new("DockerService.Status");
pub const DOCKER_SERVICE_STOP: Method<(docker::IdArgs,), ()> = Method::new("DockerService.Stop");
pub const DOCKER_SERVICE_UNWATCH: Method<(docker::WindowArgs,), ()> =
    Method::new("DockerService.Unwatch");
pub const DOCKER_SERVICE_UPDATE_CONTAINER: Method<(docker::UpdateArgs,), docker::UpdateResult> =
    Method::new("DockerService.UpdateContainer");
pub const DOCKER_SERVICE_USE_CONTEXT: Method<(docker::UseContextArgs,), docker::Status> =
    Method::new("DockerService.UseContext");
pub const DOCKER_SERVICE_VOLUMES: Method<NoArgs, Vec<docker::Volume>> =
    Method::new("DockerService.Volumes");
pub const DOCKER_SERVICE_WATCH: Method<(docker::WindowArgs,), ()> =
    Method::new("DockerService.Watch");

pub const FILE_HANDLERS_SERVICE_SET: Method<(filehandlers::SetArgs,), filehandlers::SetResult> =
    Method::new("FileHandlersService.Set");
pub const FILE_HANDLERS_SERVICE_STATUS: Method<NoArgs, filehandlers::StatusResult> =
    Method::new("FileHandlersService.Status");
pub const FILES_SERVICE_CHOOSE_FOLDER: Method<(FilesChooseFolderArgs,), FilesChooseFolderResult> =
    Method::new("FilesService.ChooseFolder");
pub const FILES_SERVICE_CHOOSE_OPEN: Method<(FilesChooseOpenArgs,), FilesChooseOpenResult> =
    Method::new("FilesService.ChooseOpen");
pub const FILES_SERVICE_CHOOSE_OPEN_MANY: Method<
    (FilesChooseOpenArgs,),
    FilesChooseOpenManyResult,
> = Method::new("FilesService.ChooseOpenMany");
pub const FILES_SERVICE_CHOOSE_SAVE: Method<(FilesChooseSaveArgs,), FilesChooseSaveResult> =
    Method::new("FilesService.ChooseSave");

pub const GIT_CREDENTIAL_SERVICE_PENDING: Method<NoArgs, Vec<GitCredentialPrompt>> =
    Method::new("GitCredentialService.Pending");
pub const GIT_CREDENTIAL_SERVICE_PROVIDE: Method<(GitCredentialProvideArgs,), bool> =
    Method::new("GitCredentialService.Provide");
pub const GIT_HOST_SERVICE_OPEN_CHANGE_REQUEST_URL: Method<(OpenChangeRequestUrlArgs,), ()> =
    Method::new("GitHostService.OpenChangeRequestURL");
pub const GIT_HOST_SERVICE_PROVIDERS: Method<NoArgs, githost::Providers> =
    Method::new("GitHostService.Providers");
pub const GIT_HOST_SERVICE_TOOLS: Method<(ToolsArgs,), ToolsResult> =
    Method::new("GitHostService.Tools");
pub const GIT_SERVICE_APP_INIT: Method<(GitAppInitArgs,), gitrpc::AppInitResult> =
    Method::new("GitService.AppInit");
pub const GIT_SERVICE_BLAME_LINE: Method<(GitBlameLineArgs,), porcelain::BlameLine> =
    Method::new("GitService.BlameLine");
pub const GIT_SERVICE_BRANCH_CHANGE_REQUEST_INDEX: Method<
    (GitBranchChangeRequestIndexArgs,),
    gitrpc::BranchChangeRequestIndexResult,
> = Method::new("GitService.BranchChangeRequestIndex");
pub const GIT_SERVICE_BRANCH_RESOLVE_CHANGE_REQUEST: Method<
    (GitBranchResolveChangeRequestArgs,),
    gitrpc::ChangeRequestLookup,
> = Method::new("GitService.BranchResolveChangeRequest");
pub const GIT_SERVICE_BRANCH_SYNC_CHANGE_REQUESTS: Method<
    (GitBranchSyncChangeRequestsArgs,),
    Empty,
> = Method::new("GitService.BranchSyncChangeRequests");
pub const GIT_SERVICE_CHANGE_REQUEST_BROWSER_URL: Method<
    (GitChangeRequestBrowserUrlArgs,),
    gitrpc::ChangeRequestBrowserUrlResult,
> = Method::new("GitService.ChangeRequestBrowserUrl");
pub const GIT_SERVICE_CHANGE_REQUEST_COMMENT: Method<
    (GitChangeRequestCommentArgs,),
    gitrpc::ChangeRequestPostResult,
> = Method::new("GitService.ChangeRequestComment");
pub const GIT_SERVICE_CHANGE_REQUEST_LINE_COMMENT: Method<
    (GitChangeRequestLineCommentArgs,),
    gitrpc::ChangeRequestLineCommentResult,
> = Method::new("GitService.ChangeRequestLineComment");
pub const GIT_SERVICE_CHANGE_REQUEST_REVIEW_STATE: Method<
    (GitChangeRequestReviewStateArgs,),
    gitrpc::ChangeRequestReviewStateResult,
> = Method::new("GitService.ChangeRequestReviewState");
pub const GIT_SERVICE_CHANGE_REQUEST_SUBMIT_REVIEW: Method<
    (GitChangeRequestSubmitReviewArgs,),
    gitrpc::ChangeRequestPostResult,
> = Method::new("GitService.ChangeRequestSubmitReview");
pub const GIT_SERVICE_COMMIT_DETAIL: Method<(GitCommitDetailArgs,), porcelain::CommitDetail> =
    Method::new("GitService.CommitDetail");
pub const GIT_SERVICE_COMMIT_FILE_DIFF: Method<
    (GitCommitFileDiffArgs,),
    gitsession::FileDiffResult,
> = Method::new("GitService.CommitFileDiff");
pub const GIT_SERVICE_COMMIT_RESOLVE_CHANGE_REQUESTS: Method<
    (GitCommitResolveChangeRequestsArgs,),
    gitrpc::ChangeRequestLookup,
> = Method::new("GitService.CommitResolveChangeRequests");
pub const GIT_SERVICE_FILE_GO_TO_TARGET: Method<(GitFileGoToTargetArgs,), gitsession::GoToTarget> =
    Method::new("GitService.FileGoToTarget");
pub const GIT_SERVICE_FILE_READ: Method<(GitFileReadArgs,), gitsession::BlobResult> =
    Method::new("GitService.FileRead");
pub const GIT_SERVICE_GIT_HOST_INFO: Method<(GitGitHostInfoArgs,), gitrpc::GitHostInfoResult> =
    Method::new("GitService.GitHostInfo");
pub const GIT_SERVICE_GRAPH_LOAD_MORE: Method<
    (GitGraphLoadMoreArgs,),
    gitrpc::GraphLoadMoreResult,
> = Method::new("GitService.GraphLoadMore");
pub const GIT_SERVICE_GRAPH_REFRESH: Method<(GitGraphRefreshArgs,), gitrpc::GraphRefreshResult> =
    Method::new("GitService.GraphRefresh");
pub const GIT_SERVICE_GRAPH_REPORT_FAILURE: Method<(GitGraphReportFailureArgs,), Empty> =
    Method::new("GitService.GraphReportFailure");
pub const GIT_SERVICE_GRAPH_STATUS: Method<(GitGraphStatusArgs,), gitrpc::GraphStatusResult> =
    Method::new("GitService.GraphStatus");
pub const GIT_SERVICE_OP_RUN: Method<(GitOpRunArgs,), gitsession::OpResult> =
    Method::new("GitService.OpRun");
pub const GIT_SERVICE_PREFLIGHT_CHECKOUT: Method<
    (GitPreflightCheckoutArgs,),
    gitpreflight::CheckoutPreflight,
> = Method::new("GitService.PreflightCheckout");
pub const GIT_SERVICE_PREFLIGHT_STASH_BRANCH: Method<
    (GitPreflightStashBranchArgs,),
    gitpreflight::StashBranchPreflight,
> = Method::new("GitService.PreflightStashBranch");
pub const GIT_SERVICE_PREFLIGHT_WORKTREE_ADD: Method<
    (GitPreflightWorktreeAddArgs,),
    gitpreflight::WorktreeAddPreflight,
> = Method::new("GitService.PreflightWorktreeAdd");
pub const GIT_SERVICE_PREFLIGHT_WORKTREE_REMOVE: Method<
    (GitPreflightWorktreeRemoveArgs,),
    gitpreflight::WorktreeRemovePreflight,
> = Method::new("GitService.PreflightWorktreeRemove");
pub const GIT_SERVICE_REFS_LIST: Method<(GitRefsListArgs,), gitsession::RefsResult> =
    Method::new("GitService.RefsList");
pub const GIT_SERVICE_REMOTE_CANCEL: Method<(GitRemoteCancelArgs,), gitrpc::RemoteCancelResult> =
    Method::new("GitService.RemoteCancel");
pub const GIT_SERVICE_REMOTE_PULL_PREFLIGHT: Method<
    (GitRemotePullPreflightArgs,),
    gitpreflight::PullPreflight,
> = Method::new("GitService.RemotePullPreflight");
pub const GIT_SERVICE_REMOTE_PUSH_PREFLIGHT: Method<
    (GitRemotePushPreflightArgs,),
    gitpreflight::PushPreflight,
> = Method::new("GitService.RemotePushPreflight");
pub const GIT_SERVICE_REMOTE_RUN: Method<(GitRemoteRunArgs,), gitsession::RemoteOpResult> =
    Method::new("GitService.RemoteRun");
pub const GIT_SERVICE_REPO_CLOSE: Method<(GitRepoCloseArgs,), Empty> =
    Method::new("GitService.RepoClose");
pub const GIT_SERVICE_REPO_OPEN: Method<(GitRepoOpenArgs,), gitrpc::RepoOpenResult> =
    Method::new("GitService.RepoOpen");
pub const GIT_SERVICE_REPO_SETTINGS_GET: Method<
    (GitRepoSettingsGetArgs,),
    gitrpc::RepoSettingsSnapshot,
> = Method::new("GitService.RepoSettingsGet");
pub const GIT_SERVICE_REPO_SETTINGS_SET: Method<
    (GitRepoSettingsSetArgs,),
    gitrpc::RepoSettingsSnapshot,
> = Method::new("GitService.RepoSettingsSet");
pub const GIT_SERVICE_RESET_WINDOW: Method<(GitResetWindowArgs,), Empty> =
    Method::new("GitService.ResetWindow");
pub const GIT_SERVICE_REVIEW_COMMENT_ADD: Method<
    (GitReviewCommentAddArgs,),
    gitrpc::ReviewCommentAddResult,
> = Method::new("GitService.ReviewCommentAdd");
pub const GIT_SERVICE_REVIEW_COMMENT_CLEAR: Method<
    (GitReviewCommentClearArgs,),
    gitrpc::ReviewCommentClearResult,
> = Method::new("GitService.ReviewCommentClear");
pub const GIT_SERVICE_REVIEW_COMMENT_EDIT: Method<
    (GitReviewCommentEditArgs,),
    gitrpc::ReviewCommentEditResult,
> = Method::new("GitService.ReviewCommentEdit");
pub const GIT_SERVICE_REVIEW_COMMENT_EXPORT: Method<
    (GitReviewCommentExportArgs,),
    gitrpc::ReviewCommentExportResult,
> = Method::new("GitService.ReviewCommentExport");
pub const GIT_SERVICE_REVIEW_COMMENT_LIST: Method<
    (GitReviewCommentListArgs,),
    gitsession::CommentListResult,
> = Method::new("GitService.ReviewCommentList");
pub const GIT_SERVICE_REVIEW_COMMENT_REMOVE: Method<
    (GitReviewCommentRemoveArgs,),
    gitrpc::ReviewCommentRemoveResult,
> = Method::new("GitService.ReviewCommentRemove");
pub const GIT_SERVICE_REVIEW_COMMENT_REPLY: Method<
    (GitReviewCommentReplyArgs,),
    gitrpc::ReviewCommentReplyResult,
> = Method::new("GitService.ReviewCommentReply");
pub const GIT_SERVICE_REVIEW_COMMENT_SET_STATE: Method<
    (GitReviewCommentSetStateArgs,),
    gitrpc::ReviewCommentSetStateResult,
> = Method::new("GitService.ReviewCommentSetState");
pub const GIT_SERVICE_REVIEW_FILE_DIFF: Method<
    (GitReviewFileDiffArgs,),
    gitsession::ReviewFileDiffResult,
> = Method::new("GitService.ReviewFileDiff");
pub const GIT_SERVICE_REVIEW_FILES: Method<(GitReviewFilesArgs,), gitsession::RangeFilesResult> =
    Method::new("GitService.ReviewFiles");
pub const GIT_SERVICE_REVIEW_MARK: Method<(GitReviewMarkArgs,), gitrpc::ReviewMarkResult> =
    Method::new("GitService.ReviewMark");
pub const GIT_SERVICE_REVIEW_MARK_MANY: Method<
    (GitReviewMarkManyArgs,),
    gitrpc::ReviewMarkManyResult,
> = Method::new("GitService.ReviewMarkMany");
pub const GIT_SERVICE_REVIEW_REMOVED_DISMISS: Method<
    (GitReviewRemovedDismissArgs,),
    gitrpc::ReviewRemovedDismissResult,
> = Method::new("GitService.ReviewRemovedDismiss");
pub const GIT_SERVICE_REVIEW_REMOVED_LIST: Method<
    (GitReviewRemovedListArgs,),
    gitsession::ReviewRemovedResult,
> = Method::new("GitService.ReviewRemovedList");
pub const GIT_SERVICE_REVIEW_RESOLVE_BASE: Method<
    (GitReviewResolveBaseArgs,),
    gitreview::BaseResolution,
> = Method::new("GitService.ReviewResolveBase");
pub const GIT_SERVICE_REVIEW_SNAPSHOT: Method<
    (GitReviewSnapshotArgs,),
    gitsession::ReviewSnapshotResult,
> = Method::new("GitService.ReviewSnapshot");
pub const GIT_SERVICE_SEARCH_RUN: Method<(GitSearchRunArgs,), gitrpc::SearchRunResult> =
    Method::new("GitService.SearchRun");
pub const GIT_SERVICE_STASH_LIST: Method<(GitStashListArgs,), gitrpc::StashListResult> =
    Method::new("GitService.StashList");
pub const GIT_SERVICE_STASH_SHOW: Method<(GitStashShowArgs,), gitsession::StashShowResult> =
    Method::new("GitService.StashShow");
pub const GIT_SERVICE_STATUS_GET: Method<(GitStatusGetArgs,), gitpreflight::StatusSummary> =
    Method::new("GitService.StatusGet");
pub const GIT_SERVICE_WORKING_DETAIL: Method<(GitWorkingDetailArgs,), gitrpc::WorkingDetailResult> =
    Method::new("GitService.WorkingDetail");
pub const GIT_SERVICE_WORKTREE_LIST: Method<(GitWorktreeListArgs,), gitrpc::WorktreeListResult> =
    Method::new("GitService.WorktreeList");

pub const HOSTS_SERVICE_ADD: Method<(HostFieldsArgs,), HostView> = Method::new("HostsService.Add");
pub const HOSTS_SERVICE_BUILD: Method<(HostIdArgs,), HostView> = Method::new("HostsService.Build");
pub const HOSTS_SERVICE_BUILD_LOG: Method<(HostIdArgs,), String> =
    Method::new("HostsService.BuildLog");
pub const HOSTS_SERVICE_LIST: Method<NoArgs, Vec<HostView>> = Method::new("HostsService.List");
pub const HOSTS_SERVICE_OPS: Method<(HostIdArgs,), Vec<HostOpView>> =
    Method::new("HostsService.Ops");
pub const HOSTS_SERVICE_RECREATE: Method<(HostIdArgs,), HostView> =
    Method::new("HostsService.Recreate");
pub const HOSTS_SERVICE_REMOVE: Method<(HostIdArgs,), ()> = Method::new("HostsService.Remove");
pub const HOSTS_SERVICE_START: Method<(HostIdArgs,), HostView> = Method::new("HostsService.Start");
pub const HOSTS_SERVICE_STOP: Method<(HostIdArgs,), HostView> = Method::new("HostsService.Stop");
pub const HOSTS_SERVICE_UPDATE: Method<(UpdateHostArgs,), HostView> =
    Method::new("HostsService.Update");

pub const KEEP_AWAKE_SERVICE_SET_MANUAL: Method<(KeepAwakeSetManualArgs,), KeepAwakeStatus> =
    Method::new("KeepAwakeService.SetManual");
pub const KEEP_AWAKE_SERVICE_STATUS: Method<NoArgs, KeepAwakeStatus> =
    Method::new("KeepAwakeService.Status");

pub const LAYOUT_SERVICE_GET_ALL: Method<NoArgs, model::Layout> =
    Method::new("LayoutService.GetAll");
pub const LAYOUT_SERVICE_SET: Method<(LayoutSetArgs,), model::Layout> =
    Method::new("LayoutService.Set");
pub const LIFECYCLE_SERVICE_CANCEL_QUIT: Method<NoArgs, ()> =
    Method::new("LifecycleService.CancelQuit");
pub const LIFECYCLE_SERVICE_CLOSE_DISCARDING: Method<(LifecycleWindowArgs,), ()> =
    Method::new("LifecycleService.CloseDiscarding");
pub const LIFECYCLE_SERVICE_CONFIRM_QUIT: Method<(LifecycleConfirmQuitArgs,), ()> =
    Method::new("LifecycleService.ConfirmQuit");
pub const LIFECYCLE_SERVICE_FLUSHED: Method<(LifecycleFlushedArgs,), ()> =
    Method::new("LifecycleService.Flushed");
pub const LIFECYCLE_SERVICE_QUIT_STATUS: Method<NoArgs, shell::QuitStatus> =
    Method::new("LifecycleService.QuitStatus");
pub const LIFECYCLE_SERVICE_SET_UNSAVED: Method<(LifecycleSetUnsavedArgs,), ()> =
    Method::new("LifecycleService.SetUnsaved");
pub const LIFECYCLE_SERVICE_WINDOW_FLUSHED: Method<(LifecycleWindowFlushedArgs,), ()> =
    Method::new("LifecycleService.WindowFlushed");
pub const LINK_SERVICE_OPEN_EXTERNAL: Method<(LinkOpenExternalArgs,), ()> =
    Method::new("LinkService.OpenExternal");
pub const LLM_PROMPTS_SERVICE_LIST: Method<NoArgs, llmprompts::PromptList> =
    Method::new("LlmPromptsService.List");
pub const LLM_PROMPTS_SERVICE_PREVIEW: Method<
    (llmprompts::PreviewArgs,),
    llmprompts::PromptPreview,
> = Method::new("LlmPromptsService.Preview");
pub const LLM_PROMPTS_SERVICE_SAVE: Method<(llmprompts::SaveArgs,), llmprompts::PromptList> =
    Method::new("LlmPromptsService.Save");

pub const MOBILE_ACCESS_SERVICE_APPROVE: Method<(MobileIdArgs,), MobilePairingActionResult> =
    Method::new("MobileAccessService.Approve");
pub const MOBILE_ACCESS_SERVICE_DENY: Method<(MobileIdArgs,), MobilePairingActionResult> =
    Method::new("MobileAccessService.Deny");
pub const MOBILE_ACCESS_SERVICE_DEVICES: Method<NoArgs, Vec<model::MobileDevice>> =
    Method::new("MobileAccessService.Devices");
pub const MOBILE_ACCESS_SERVICE_FORGET_NETWORK: Method<NoArgs, MobileStatus> =
    Method::new("MobileAccessService.ForgetNetwork");
pub const MOBILE_ACCESS_SERVICE_LAUNCH_OPENED: Method<(MobileLaunchOpenedArgs,), ()> =
    Method::new("MobileAccessService.LaunchOpened");
pub const MOBILE_ACCESS_SERVICE_PENDING_PAIRING: Method<NoArgs, MobilePairingSnapshot> =
    Method::new("MobileAccessService.PendingPairing");
pub const MOBILE_ACCESS_SERVICE_RECLAIM_TERMINAL: Method<(MobileReclaimArgs,), ()> =
    Method::new("MobileAccessService.ReclaimTerminal");
pub const MOBILE_ACCESS_SERVICE_REVOKE: Method<(MobileIdArgs,), ()> =
    Method::new("MobileAccessService.Revoke");
pub const MOBILE_ACCESS_SERVICE_SET_AGENT_INPUT_ENABLED: Method<
    (MobileSetAgentInputArgs,),
    MobileStatus,
> = Method::new("MobileAccessService.SetAgentInputEnabled");
pub const MOBILE_ACCESS_SERVICE_SET_DEVICE_PERMISSIONS: Method<(MobileDevicePermissionsArgs,), ()> =
    Method::new("MobileAccessService.SetDevicePermissions");
pub const MOBILE_ACCESS_SERVICE_SET_ENABLED: Method<(MobileSetEnabledArgs,), MobileStatus> =
    Method::new("MobileAccessService.SetEnabled");
pub const MOBILE_ACCESS_SERVICE_SET_PORT: Method<(MobileSetPortArgs,), MobileStatus> =
    Method::new("MobileAccessService.SetPort");
pub const MOBILE_ACCESS_SERVICE_STATUS: Method<NoArgs, MobileStatus> =
    Method::new("MobileAccessService.Status");
pub const MOBILE_ACCESS_SERVICE_TERMINAL_HOLDS: Method<NoArgs, Vec<mobileterm::Hold>> =
    Method::new("MobileAccessService.TerminalHolds");
pub const MOBILE_ACCESS_SERVICE_TRUST_CURRENT_NETWORK: Method<NoArgs, MobileStatus> =
    Method::new("MobileAccessService.TrustCurrentNetwork");
pub const OPENED_FILES_SERVICE_IS_FILES_WINDOW: Method<(OpenedFilesWindowArgs,), bool> =
    Method::new("OpenedFilesService.IsFilesWindow");
pub const OPENED_FILES_SERVICE_PENDING: Method<
    (OpenedFilesPendingArgs,),
    Vec<openedfiles::Target>,
> = Method::new("OpenedFilesService.Pending");
pub const OPENED_FILES_SERVICE_READ: Method<(OpenedFilesReadArgs,), codeworkspace::FileContent> =
    Method::new("OpenedFilesService.Read");
pub const OPENED_FILES_SERVICE_TERMINAL_OPEN: Method<(OpenedFilesTerminalOpenArgs,), ()> =
    Method::new("OpenedFilesService.TerminalOpen");
pub const OPENED_FILES_SERVICE_TERMINAL_RESOLVE: Method<
    (OpenedFilesTerminalResolveArgs,),
    OpenedFilesTerminalResolveResult,
> = Method::new("OpenedFilesService.TerminalResolve");
pub const OPENED_FILES_SERVICE_WRITE: Method<(OpenedFilesWriteArgs,), CodeWorkspaceWriteResult> =
    Method::new("OpenedFilesService.Write");
pub const OPS_SERVICE_CANCEL: Method<(OpsCancelArgs,), ()> = Method::new("OpsService.Cancel");
pub const OPS_SERVICE_RECENT: Method<(OpsRecentArgs,), Vec<oplog::Record>> =
    Method::new("OpsService.Recent");

pub const PROMPTS_SERVICE_CLAIM: Method<(prompts::ClaimArgs,), ()> =
    Method::new("PromptsService.Claim");
pub const PROMPTS_SERVICE_DISMISS: Method<(prompts::IdArgs,), ()> =
    Method::new("PromptsService.Dismiss");
pub const PROMPTS_SERVICE_LIST: Method<NoArgs, Vec<prompts::Routed>> =
    Method::new("PromptsService.List");
pub const PROMPTS_SERVICE_MAIN_WINDOW: Method<NoArgs, String> =
    Method::new("PromptsService.MainWindow");
pub const PROMPTS_SERVICE_RAISE: Method<(prompts::RaiseArgs,), ()> =
    Method::new("PromptsService.Raise");
pub const PROMPTS_SERVICE_SEND_TEST: Method<NoArgs, ()> = Method::new("PromptsService.SendTest");
pub const PROOF_SERVICE_ADD_SHOT_CLIP: Method<(ProofAddShotClipArgs,), ()> =
    Method::new("ProofService.AddShotClip");
pub const PROOF_SERVICE_CHOOSE_SHOT_LOCATION: Method<NoArgs, ProofChooseShotLocationResult> =
    Method::new("ProofService.ChooseShotLocation");
pub const PROOF_SERVICE_CLOSE_SHOT_CLIP: Method<(ProofShotClipArgs,), ()> =
    Method::new("ProofService.CloseShotClip");
pub const PROOF_SERVICE_CLOSE_SHOT_FOLDER: Method<(ProofShotFolderArgs,), ()> =
    Method::new("ProofService.CloseShotFolder");
pub const PROOF_SERVICE_COMMIT_SHOT_CLIP: Method<(ProofShotClipArgs,), ProofCommitShotClipResult> =
    Method::new("ProofService.CommitShotClip");
pub const PROOF_SERVICE_DELETE: Method<(ProofSessionArgs,), ()> =
    Method::new("ProofService.Delete");
pub const PROOF_SERVICE_OPEN_FOLDER: Method<(ProofSessionArgs,), ()> =
    Method::new("ProofService.OpenFolder");
pub const PROOF_SERVICE_OPEN_SHOT_CLIP: Method<NoArgs, ProofShotClipResult> =
    Method::new("ProofService.OpenShotClip");
pub const PROOF_SERVICE_OPEN_SHOT_FOLDER: Method<
    (ProofOpenShotFolderArgs,),
    ProofShotFolderResult,
> = Method::new("ProofService.OpenShotFolder");
pub const PROOF_SERVICE_OPEN_WINDOW: Method<(ProofOpenArgs,), ProofOpenResult> =
    Method::new("ProofService.OpenWindow");
pub const PROOF_SERVICE_RESET_SHOT_LOCATION: Method<NoArgs, ProofShotLocation> =
    Method::new("ProofService.ResetShotLocation");
pub const PROOF_SERVICE_REVEAL_FOLDER: Method<(ProofSessionArgs,), ()> =
    Method::new("ProofService.RevealFolder");
pub const PROOF_SERVICE_REVEAL_SHOT_FOLDER: Method<(ProofShotFolderArgs,), ()> =
    Method::new("ProofService.RevealShotFolder");
pub const PROOF_SERVICE_SAVE_PNG_TO: Method<(ProofSavePngToArgs,), ProofSavePngToResult> =
    Method::new("ProofService.SavePngTo");
pub const PROOF_SERVICE_SESSION: Method<(ProofSessionArgs,), proof::Detail> =
    Method::new("ProofService.Session");
pub const PROOF_SERVICE_SET_VIEW_STATE: Method<(ProofSetViewStateArgs,), ()> =
    Method::new("ProofService.SetViewState");
pub const PROOF_SERVICE_SHOT_CLIPBOARD: Method<NoArgs, ProofShotClipboard> =
    Method::new("ProofService.ShotClipboard");
pub const PROOF_SERVICE_SHOT_LOCATION: Method<NoArgs, ProofShotLocation> =
    Method::new("ProofService.ShotLocation");
pub const PROOF_SERVICE_STEP: Method<(ProofStepArgs,), proof::StepDetail> =
    Method::new("ProofService.Step");
pub const PROOF_SERVICE_VIEW_STATE: Method<(ProofRevArgs,), Vec<proof::ViewStateEntry>> =
    Method::new("ProofService.ViewState");
pub const PROOF_SERVICE_WINDOW_TARGET: Method<(ProofWindowKeyArgs,), ProofWindowTarget> =
    Method::new("ProofService.WindowTarget");

pub const REPO_CONFIG_SERVICE_FILE: Method<(repocfg::FileArgs,), repocfg::FileView> =
    Method::new("RepoConfigService.File");
pub const REPO_CONFIG_SERVICE_FORM: Method<(repocfg::FormArgs,), configfs::FormResult> =
    Method::new("RepoConfigService.Form");
pub const REPO_CONFIG_SERVICE_LIST: Method<NoArgs, repocfg::ListView> =
    Method::new("RepoConfigService.List");
pub const REPO_CONFIG_SERVICE_SAVE_FILE: Method<(repocfg::SaveArgs,), repocfg::FileView> =
    Method::new("RepoConfigService.SaveFile");

pub const SCRIPT_RUNS_SERVICE_CONFIRM_ACCEPT: Method<
    (scriptruns::ConfirmArgs,),
    scriptruns::Started,
> = Method::new("ScriptRunsService.ConfirmAccept");
pub const SCRIPT_RUNS_SERVICE_CONFIRM_DECLINE: Method<(scriptruns::IdArgs,), ()> =
    Method::new("ScriptRunsService.ConfirmDecline");
pub const SCRIPT_RUNS_SERVICE_GET: Method<(scriptruns::IdArgs,), scriptruns::Run> =
    Method::new("ScriptRunsService.Get");
pub const SCRIPT_RUNS_SERVICE_LIST: Method<(scriptruns::ListArgs,), Vec<scriptruns::Run>> =
    Method::new("ScriptRunsService.List");
pub const SCRIPT_RUNS_SERVICE_MCP_SERVERS: Method<NoArgs, agentcfg::ServerList> =
    Method::new("ScriptRunsService.McpServers");
pub const SCRIPT_RUNS_SERVICE_NEXT_FIRES: Method<(scriptruns::NextFiresArgs,), Vec<i64>> =
    Method::new("ScriptRunsService.NextFires");
pub const SCRIPT_RUNS_SERVICE_PREVIEW: Method<(scriptruns::RunArgs,), scriptruns::Preview> =
    Method::new("ScriptRunsService.Preview");
pub const SCRIPT_RUNS_SERVICE_READ_LOG: Method<(scriptruns::ReadLogArgs,), scriptruns::LogPage> =
    Method::new("ScriptRunsService.ReadLog");
pub const SCRIPT_RUNS_SERVICE_RESOLVE_DIR: Method<(scriptruns::ResolveDirArgs,), scripts::Dir> =
    Method::new("ScriptRunsService.ResolveDir");
pub const SCRIPT_RUNS_SERVICE_RESTORE: Method<
    (scriptruns::RestoreArgs,),
    scriptruns::RestoreResult,
> = Method::new("ScriptRunsService.Restore");
pub const SCRIPT_RUNS_SERVICE_RESTORE_DISMISS: Method<NoArgs, ()> =
    Method::new("ScriptRunsService.RestoreDismiss");
pub const SCRIPT_RUNS_SERVICE_RESTORE_STATE: Method<NoArgs, scriptruns::RestoreState> =
    Method::new("ScriptRunsService.RestoreState");
pub const SCRIPT_RUNS_SERVICE_RESUME: Method<(scriptruns::IdArgs,), scriptruns::Started> =
    Method::new("ScriptRunsService.Resume");
pub const SCRIPT_RUNS_SERVICE_RESUME_COMMAND: Method<
    (scriptruns::ResumeCommandArgs,),
    scriptruns::ResumeLaunch,
> = Method::new("ScriptRunsService.ResumeCommand");
pub const SCRIPT_RUNS_SERVICE_RUN_SCHEDULE_NOW: Method<
    (scriptruns::ScheduleStartArgs,),
    scriptruns::Started,
> = Method::new("ScriptRunsService.RunScheduleNow");
pub const SCRIPT_RUNS_SERVICE_SCHEDULE_PREVIEW: Method<
    (scriptruns::ScheduleArgs,),
    scriptruns::Preview,
> = Method::new("ScriptRunsService.SchedulePreview");
pub const SCRIPT_RUNS_SERVICE_START: Method<(scriptruns::StartArgs,), scriptruns::Started> =
    Method::new("ScriptRunsService.Start");
pub const SCRIPT_RUNS_SERVICE_STOP: Method<(scriptruns::IdArgs,), ()> =
    Method::new("ScriptRunsService.Stop");
pub const SESSION_RESTORE_SERVICE_CLAIM: Method<NoArgs, bool> =
    Method::new("SessionRestoreService.Claim");
pub const SESSION_RESTORE_SERVICE_CLOSE: Method<NoArgs, ()> =
    Method::new("SessionRestoreService.Close");
pub const SESSION_RESTORE_SERVICE_RESTORE: Method<(sessionrestore::Args,), sessionrestore::Result> =
    Method::new("SessionRestoreService.Restore");
pub const SESSION_RESTORE_SERVICE_STATE: Method<NoArgs, sessionrestore::State> =
    Method::new("SessionRestoreService.State");
pub const SETTINGS_SERVICE_GET_ALL: Method<NoArgs, model::Settings> =
    Method::new("SettingsService.GetAll");
pub const SETTINGS_SERVICE_SET: Method<(SettingsSetArgs,), model::Settings> =
    Method::new("SettingsService.Set");
pub const TABS_SERVICE_CAPABILITIES: Method<NoArgs, TabCaps> =
    Method::new("TabsService.Capabilities");
pub const TABS_SERVICE_CLOSE_EMPTY_WINDOW: Method<(TabsListArgs,), bool> =
    Method::new("TabsService.CloseEmptyWindow");
pub const TABS_SERVICE_INBOUND: Method<(TabsListArgs,), Vec<TabInbound>> =
    Method::new("TabsService.Inbound");
pub const TABS_SERVICE_LIST: Method<(TabsListArgs,), Vec<model::TabRecord>> =
    Method::new("TabsService.List");
pub const TABS_SERVICE_MOVE: Method<(TabsMoveArgs,), TabsMoveResult> =
    Method::new("TabsService.Move");
pub const TABS_SERVICE_SAVE: Method<(TabsSaveArgs,), ()> = Method::new("TabsService.Save");
pub const TABS_SERVICE_TARGETS: Method<(TabsListArgs,), Vec<TabWindowTarget>> =
    Method::new("TabsService.Targets");
pub const TERMINAL_SERVICE_ADOPT: Method<(terminal::AdoptArgs,), terminal::AdoptResult> =
    Method::new("TerminalService.Adopt");
pub const TERMINAL_SERVICE_AGENT_SESSIONS: Method<NoArgs, AgentSessionsEvent> =
    Method::new("TerminalService.AgentSessions");
pub const TERMINAL_SERVICE_CLAIM: Method<(terminal::AdoptArgs,), terminal::AdoptResult> =
    Method::new("TerminalService.Claim");
pub const TERMINAL_SERVICE_CLOSE: Method<(terminal::CloseArgs,), ()> =
    Method::new("TerminalService.Close");
pub const TERMINAL_SERVICE_DEFAULT_CWD: Method<NoArgs, terminal::DefaultCwdResult> =
    Method::new("TerminalService.DefaultCwd");
pub const TERMINAL_SERVICE_HOLD: Method<(terminal::HoldArgs,), terminal::HoldResult> =
    Method::new("TerminalService.Hold");
pub const TERMINAL_SERVICE_OPEN: Method<(terminal::OpenArgs,), terminal::OpenResult> =
    Method::new("TerminalService.Open");
pub const TERMINAL_SERVICE_RELEASE: Method<(terminal::HoldArgs,), ()> =
    Method::new("TerminalService.Release");
pub const TERMINAL_SERVICE_RESIZE: Method<(terminal::ResizeArgs,), ()> =
    Method::new("TerminalService.Resize");
pub const TERMINAL_SERVICE_WRITE: Method<(terminal::WriteArgs,), ()> =
    Method::new("TerminalService.Write");

pub const UPDATE_SERVICE_CANCEL_INSTALL: Method<NoArgs, ()> =
    Method::new("UpdateService.CancelInstall");
pub const UPDATE_SERVICE_CHECK: Method<NoArgs, UpdateStatus> = Method::new("UpdateService.Check");
pub const UPDATE_SERVICE_INSTALL_UPDATE: Method<NoArgs, ()> =
    Method::new("UpdateService.InstallUpdate");
pub const UPDATE_SERVICE_STATUS: Method<NoArgs, UpdateStatus> = Method::new("UpdateService.Status");

pub const WINDOWS_SERVICE_ENSURE: Method<(windowsvc::EnsureArgs,), windowsvc::EnsureResult> =
    Method::new("WindowsService.Ensure");
pub const WINDOWS_SERVICE_OPEN_NEW: Method<NoArgs, ()> = Method::new("WindowsService.OpenNew");
pub const WINDOWS_SERVICE_SET_MODE: Method<(windowsvc::SetModeArgs,), ()> =
    Method::new("WindowsService.SetMode");
pub const WORK_SERVICE_ASK_STOP_ALL: Method<(WorkHostArgs,), ()> =
    Method::new("WorkService.AskStopAll");
pub const WORK_SERVICE_DISMISS_STOP_ALL: Method<(WorkHostArgs,), ()> =
    Method::new("WorkService.DismissStopAll");
pub const WORK_SERVICE_LIVE: Method<(WorkHostArgs,), livework::Summary> =
    Method::new("WorkService.Live");
pub const WORK_SERVICE_STOP_ALL: Method<(WorkHostArgs,), ()> = Method::new("WorkService.StopAll");
