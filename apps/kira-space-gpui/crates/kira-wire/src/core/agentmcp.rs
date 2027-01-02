use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct MessageResult {
    #[serde(rename = "Delivered", deserialize_with = "crate::null_default")]
    pub delivered: Vec<String>,
    #[serde(rename = "Queued", deserialize_with = "crate::null_default")]
    pub queued: Vec<String>,
    #[serde(rename = "Note")]
    pub note: String,
}
