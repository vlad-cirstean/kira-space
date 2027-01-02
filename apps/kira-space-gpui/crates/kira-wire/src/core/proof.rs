use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Changed {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StepMeta {
    pub ordinal: i64,
    pub id: String,
    pub description: String,
    pub language: String,
    pub source: String,
    pub view: String,
    pub bytes: i64,
    pub diff: String,
    #[serde(rename = "originOrdinal", deserialize_with = "crate::required")]
    pub origin_ordinal: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Revision {
    pub rev: i64,
    pub reason: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub steps: Vec<StepMeta>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Detail {
    pub id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    pub slug: String,
    pub name: String,
    pub summary: String,
    #[serde(rename = "closedAt")]
    pub closed_at: i64,
    pub current: Revision,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StepDetail {
    pub ordinal: i64,
    pub id: String,
    pub description: String,
    pub language: String,
    pub source: String,
    pub view: String,
    pub bytes: i64,
    pub diff: String,
    #[serde(rename = "originOrdinal", deserialize_with = "crate::required")]
    pub origin_ordinal: Option<i64>,
    pub query: String,
    pub data: Json,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Selection {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col: Option<i64>,
    #[serde(rename = "anchorRow", default, skip_serializing_if = "Option::is_none")]
    pub anchor_row: Option<i64>,
    #[serde(rename = "anchorCol", default, skip_serializing_if = "Option::is_none")]
    pub anchor_col: Option<i64>,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub rows: Vec<i64>,
    #[serde(
        default,
        deserialize_with = "crate::null_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub cols: Vec<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ViewState {
    #[serde(rename = "queryScrollTop")]
    pub query_scroll_top: f64,
    #[serde(rename = "resultScrollTop")]
    pub result_scroll_top: f64,
    #[serde(rename = "resultScrollLeft")]
    pub result_scroll_left: f64,
    #[serde(deserialize_with = "crate::required")]
    pub selection: Option<Selection>,
    #[serde(rename = "selectedRow", deserialize_with = "crate::required")]
    pub selected_row: Option<i64>,
    #[serde(deserialize_with = "crate::null_default")]
    pub expanded: Vec<String>,
    #[serde(rename = "columnWidths", deserialize_with = "crate::null_default")]
    pub column_widths: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ViewStateEntry {
    pub ordinal: i64,
    pub state: ViewState,
}
