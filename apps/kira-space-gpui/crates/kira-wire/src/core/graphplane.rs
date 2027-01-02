use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct InFrame {
    pub t: String,
    pub id: i64,
    #[serde(rename = "windowKey")]
    pub window_key: String,
    pub params: Json,
    pub credit: i64,
    pub n: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct WireError {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct OutHeader {
    pub t: String,
    pub id: i64,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub chunk: Json,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<WireError>,
}
