use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct GitStatus {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub probed: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detected: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub required: String,
    #[serde(
        rename = "settingId",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub setting_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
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
pub struct RepoSummary {
    #[serde(rename = "repoId")]
    pub repo_id: String,
    pub root: String,
    #[serde(rename = "gitDir")]
    pub git_dir: String,
    #[serde(rename = "commonDir")]
    pub common_dir: String,
    #[serde(rename = "isBare")]
    pub is_bare: bool,
    #[serde(rename = "isLinkedWorktree")]
    pub is_linked_worktree: bool,
    pub head: HeadState,
}
