use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Row {
    pub id: String,
    pub module: String,
    pub file: String,
    pub entry: String,
    pub kind: String,
    pub deactivated: bool,
    #[serde(rename = "runsCommands")]
    pub runs_commands: bool,
    pub problem: String,
    #[serde(rename = "unsetSecrets", deserialize_with = "crate::null_default")]
    pub unset_secrets: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub repo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileDiff {
    pub module: String,
    pub file: String,
    pub current: String,
    pub after: String,
    #[serde(rename = "currentExists")]
    pub current_exists: bool,
    #[serde(rename = "afterExists")]
    pub after_exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Preview {
    pub token: String,
    pub commit: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub rows: Vec<Row>,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<FileDiff>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ApplyResult {
    pub applied: i64,
    pub kept: i64,
    pub blocked: i64,
    pub backup: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Problem {
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ModuleInfo {
    pub name: String,
    pub mode: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub modes: Vec<String>,
    pub units: i64,
    pub deactivated: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Status {
    pub configured: bool,
    pub url: String,
    pub branch: String,
    #[serde(rename = "fetchMinutes")]
    pub fetch_minutes: i64,
    pub fetched: String,
    pub applied: String,
    #[serde(rename = "fetchedAt")]
    pub fetched_at: String,
    #[serde(rename = "appliedAt")]
    pub applied_at: String,
    pub fetching: bool,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<Problem>,
    pub changes: i64,
    pub available: bool,
    #[serde(rename = "showToast")]
    pub show_toast: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub modules: Vec<ModuleInfo>,
}
