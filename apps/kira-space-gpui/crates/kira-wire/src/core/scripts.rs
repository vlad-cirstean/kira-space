use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::configfs;
use crate::secrets;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FormArgs {
    pub file: String,
    pub text: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub edits: Vec<configfs::Edit>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MoveArgs {
    pub id: String,
    pub collection: String,
    #[serde(rename = "beforeId")]
    pub before_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RenameCollectionArgs {
    pub name: String,
    #[serde(rename = "newName")]
    pub new_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DeleteCollectionArgs {
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileView {
    pub file: String,
    pub path: String,
    pub text: String,
    pub hash: String,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<configfs::ViewProblem>,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
    pub editable: bool,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct McpAccess {
    pub enabled: bool,
    pub description: String,
    pub run: String,
    pub mode: String,
    pub timeout: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Schedule {
    pub cron: String,
    pub timezone: String,
    pub enabled: bool,
    pub confirm: bool,
    pub timeout: String,
    #[serde(deserialize_with = "crate::null_entries")]
    pub params: BTreeMap<String, Vec<String>>,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Param {
    pub name: String,
    pub r#type: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub options: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub default: Vec<String>,
    pub required: bool,
    pub secret: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct McpChoice {
    pub server: String,
    #[serde(rename = "allTools")]
    pub all_tools: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Smart {
    pub model: String,
    #[serde(rename = "maxBudgetUsd")]
    pub max_budget_usd: f64,
    #[serde(rename = "noCostCap")]
    pub no_cost_cap: bool,
    pub timeout: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub tools: Vec<String>,
    #[serde(rename = "bashPatterns", deserialize_with = "crate::null_default")]
    pub bash_patterns: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub mcp: Vec<McpChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct CustomScript {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(rename = "workingDir")]
    pub working_dir: String,
    #[serde(rename = "dirMode")]
    pub dir_mode: String,
    pub color: String,
    pub collection: String,
    #[serde(rename = "sortOrder")]
    pub sort_order: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
    pub kind: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub params: Vec<Param>,
    #[serde(deserialize_with = "crate::required")]
    pub smart: Option<Smart>,
    #[serde(rename = "useAdeDir")]
    pub use_ade_dir: bool,
    #[serde(deserialize_with = "crate::required")]
    pub schedule: Option<Schedule>,
    pub environment: String,
    #[serde(deserialize_with = "crate::required")]
    pub mcp: Option<McpAccess>,
    #[serde(rename = "savedSecrets", deserialize_with = "crate::null_default")]
    pub saved_secrets: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Collection {
    pub name: String,
    #[serde(rename = "sortOrder")]
    pub sort_order: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileProblem {
    pub file: String,
    pub id: String,
    pub line: i64,
    pub message: String,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Snapshot {
    pub dir: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub collections: Vec<Collection>,
    #[serde(deserialize_with = "crate::null_default")]
    pub scripts: Vec<CustomScript>,
    #[serde(deserialize_with = "crate::null_default")]
    pub problems: Vec<FileProblem>,
    #[serde(rename = "secretStorage")]
    pub secret_storage: secrets::Status,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CustomScriptFields {
    pub name: String,
    pub command: String,
    #[serde(rename = "workingDir")]
    pub working_dir: String,
    #[serde(rename = "dirMode")]
    pub dir_mode: String,
    pub color: String,
    pub collection: String,
    pub kind: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub params: Vec<Param>,
    pub smart: Option<Smart>,
    #[serde(rename = "useAdeDir")]
    pub use_ade_dir: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub environment: String,
    pub schedule: Option<Schedule>,
    pub mcp: Option<McpAccess>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CreateArgs {
    pub fields: CustomScriptFields,
    #[serde(rename = "secretValues", deserialize_with = "crate::null_default")]
    pub secret_values: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DeleteArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileArgs {
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SaveFileArgs {
    pub file: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetSecretsArgs {
    pub id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub values: BTreeMap<String, Option<String>>,
}

impl std::fmt::Debug for SetSecretsArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetSecretsArgs")
            .field("id", &self.id)
            .field("values", &self.values.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetScheduleTargetArgs {
    pub id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReorderArgs {
    pub collection: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReorderCollectionsArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Part {
    pub text: String,
    pub var: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Dir {
    pub path: String,
    pub mode: String,
    pub base: String,
    pub blocker: String,
    pub branch: String,
    pub pending: bool,
}
