use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HotkeyState {
    pub state: String,
    pub accelerator: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct QuitStatus {
    pub asking: bool,
    pub agents: i64,
    pub runs: i64,
    pub scripts: i64,
    pub other: i64,
    pub keepable: i64,
    pub unsaved: i64,
}
