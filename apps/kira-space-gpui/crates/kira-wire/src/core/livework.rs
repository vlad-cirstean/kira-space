use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct HostSummary {
    pub host: String,
    pub name: String,
    pub total: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Summary {
    pub agents: i64,
    pub runs: i64,
    pub scripts: i64,
    pub other: i64,
    pub keepable: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub hosts: Vec<HostSummary>,
}
