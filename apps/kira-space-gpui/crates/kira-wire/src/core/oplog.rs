use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Step {
    pub argv: String,
    #[serde(rename = "readOnly")]
    pub read_only: bool,
    #[serde(rename = "exitCode", deserialize_with = "crate::required")]
    pub exit_code: Option<i64>,
    #[serde(rename = "durationMs", deserialize_with = "crate::required")]
    pub duration_ms: Option<i64>,
    pub status: String,
    #[serde(deserialize_with = "crate::required")]
    pub stderr: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Record {
    pub id: String,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "durationMs", deserialize_with = "crate::required")]
    pub duration_ms: Option<i64>,
    pub category: String,
    pub kind: String,
    pub status: String,
    pub module: String,
    pub trigger: String,
    pub source: String,
    pub subject: String,
    #[serde(deserialize_with = "crate::required")]
    pub command: Option<String>,
    #[serde(deserialize_with = "crate::required")]
    pub error: Option<String>,
    #[serde(rename = "repoRoot")]
    pub repo_root: String,
    #[serde(rename = "repoName")]
    pub repo_name: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "parentId")]
    pub parent_id: String,
    pub background: bool,
    pub repeat: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub steps: Vec<Step>,
    #[serde(rename = "stepsDropped")]
    pub steps_dropped: i64,
    pub cancellable: bool,
    #[serde(rename = "connectionId", deserialize_with = "crate::required")]
    pub connection_id: Option<String>,
    #[serde(rename = "tabId", deserialize_with = "crate::required")]
    pub tab_id: Option<String>,
    #[serde(deserialize_with = "crate::required")]
    pub rows: Option<i64>,
    #[serde(rename = "commandTruncated")]
    pub command_truncated: bool,
    #[serde(deserialize_with = "crate::required")]
    pub path: Option<String>,
    #[serde(rename = "delayMs", default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<i64>,
}
