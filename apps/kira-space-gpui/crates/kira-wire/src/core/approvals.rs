use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Origin {
    pub client: String,
    pub cwd: String,
    pub task: String,
    #[serde(rename = "taskId", default, skip_serializing_if = "String::is_empty")]
    pub task_id: String,
    pub step: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Target {
    pub name: String,
    pub kind: String,
    pub color: String,
    #[serde(rename = "readOnly")]
    pub read_only: bool,
    pub location: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Operation {
    pub class: String,
    pub tone: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Item {
    pub id: String,
    pub kind: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "expiresAt")]
    pub expires_at: i64,
    pub origin: Origin,
    pub target: Target,
    pub operation: Operation,
    pub reason: String,
    #[serde(
        rename = "agentNote",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub agent_note: String,
    pub payload: Json,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Result {
    pub id: String,
    pub code: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AnswerArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
    pub approve: bool,
    #[serde(
        deserialize_with = "crate::null_default",
        serialize_with = "crate::empty_as_null"
    )]
    pub options: BTreeMap<String, Json>,
}
