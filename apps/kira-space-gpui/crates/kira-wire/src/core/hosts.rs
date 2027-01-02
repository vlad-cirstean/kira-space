use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ImageSpec {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
    #[serde(
        rename = "setupScript",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub setup_script: String,
}
