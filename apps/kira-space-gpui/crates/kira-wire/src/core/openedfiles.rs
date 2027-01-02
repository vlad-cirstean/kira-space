use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Target {
    pub path: String,
    #[serde(rename = "repoId")]
    pub repo_id: String,
    #[serde(rename = "relPath")]
    pub rel_path: String,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub line: i64,
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub col: i64,
}
