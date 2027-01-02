use serde::{Deserialize, Serialize};

use crate::gitsession;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DeviceBody {
    #[serde(rename = "deviceId")]
    pub device_id: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PlanSettings {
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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DockerSummary {
    pub state: String,
    pub reason: String,
    pub running: i64,
    pub stopped: i64,
    pub total: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct Computer {
    pub docker: Option<DockerSummary>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LaunchResult {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct PermissionsBody {
    pub write: bool,
    #[serde(rename = "agentInput")]
    pub agent_input: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MeBody {
    #[serde(rename = "deviceId")]
    pub device_id: String,
    pub label: String,
    pub permissions: PermissionsBody,
    #[serde(rename = "agentInputGlobal")]
    pub agent_input_global: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskStatusResult {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskDoneRequest {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub done: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct TaskDoneResult {
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ReviewReplyResult {
    pub comment: gitsession::CommentEntry,
}
