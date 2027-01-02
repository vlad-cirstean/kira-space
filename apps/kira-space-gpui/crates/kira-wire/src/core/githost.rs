use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Link {
    pub provider: String,
    pub kind: String,
    pub r#ref: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Info {
    pub id: String,
    pub label: String,
    #[serde(rename = "changeRequest")]
    pub change_request: String,
    #[serde(rename = "changeRequestNoun")]
    pub change_request_noun: String,
    #[serde(rename = "changeRequestShort")]
    pub change_request_short: String,
    pub cli: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Providers {
    #[serde(deserialize_with = "crate::null_default")]
    pub providers: Vec<Info>,
}
