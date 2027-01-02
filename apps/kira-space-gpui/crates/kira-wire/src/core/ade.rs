use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentItem {
    pub id: String,
    pub kind: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "taskTitle")]
    pub task_title: String,
    #[serde(rename = "branchId")]
    pub branch_id: String,
    #[serde(rename = "branchLabel")]
    pub branch_label: String,
    pub provider: String,
    pub mode: String,
    pub working: bool,
    pub r#continue: String,
    #[serde(rename = "continueDefault")]
    pub continue_default: bool,
    pub state: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AgentChoice {
    pub id: String,
    pub r#continue: bool,
}
