use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RefUpdate {
    pub r#ref: String,
    #[serde(deserialize_with = "crate::required")]
    pub from: Option<String>,
    #[serde(deserialize_with = "crate::required")]
    pub to: Option<String>,
    pub forced: bool,
}
