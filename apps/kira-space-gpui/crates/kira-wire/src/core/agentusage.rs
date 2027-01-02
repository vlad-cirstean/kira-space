use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Window {
    #[serde(rename = "usedPercent")]
    pub used_percent: f64,
    #[serde(rename = "resetsAt")]
    pub resets_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Snapshot {
    pub state: String,
    #[serde(rename = "fiveHour", deserialize_with = "crate::required")]
    pub five_hour: Option<Window>,
    #[serde(rename = "sevenDay", deserialize_with = "crate::required")]
    pub seven_day: Option<Window>,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}
