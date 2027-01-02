use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DefaultCwdResult {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OpenResult {
    pub shell: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WriteArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub data: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ResizeArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cols: i64,
    pub rows: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CloseArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct HoldArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HoldResult {
    pub end: i64,
    pub live: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct AdoptArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AdoptResult {
    pub data: String,
    pub end: i64,
    pub truncated: bool,
    pub exited: bool,
    #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Event {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    pub end: i64,
    pub exited: bool,
    #[serde(rename = "exitCode", default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct OpenArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cwd: String,
    pub cols: i64,
    pub rows: i64,
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub command: String,
    #[serde(rename = "launchKind")]
    pub launch_kind: String,
    #[serde(rename = "scriptId")]
    pub script_id: String,
    #[serde(rename = "scriptLaunchToken")]
    pub script_launch_token: String,
    #[serde(rename = "agentLaunchToken")]
    pub agent_launch_token: String,
}
