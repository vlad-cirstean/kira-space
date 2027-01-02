use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct App {
    pub path: String,
    #[serde(rename = "bundleId")]
    pub bundle_id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ExtStatus {
    pub ext: String,
    pub uti: String,
    pub state: String,
    #[serde(deserialize_with = "crate::required")]
    pub handler: Option<App>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Group {
    pub id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub extensions: Vec<ExtStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatusResult {
    pub supported: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SetArgs {
    #[serde(deserialize_with = "crate::null_default")]
    pub exts: Vec<String>,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SetResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub unrestored: Vec<String>,
}
