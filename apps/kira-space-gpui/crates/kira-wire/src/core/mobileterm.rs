use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Hold {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "deviceId")]
    pub device_id: String,
    pub label: String,
    pub connected: bool,
    pub since: i64,
    #[serde(rename = "returnsAt")]
    pub returns_at: i64,
}
