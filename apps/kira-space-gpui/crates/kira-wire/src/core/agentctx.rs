use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SaveArgs {
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ViewProblem {
    pub line: i64,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct View {
    pub folder: String,
    pub file: String,
    pub path: String,
    pub exists: bool,
    pub text: String,
    pub hash: String,
    pub editable: bool,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<ViewProblem>,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
    #[serde(rename = "maxBytes")]
    pub max_bytes: i64,
    #[serde(rename = "keepsOnResume", deserialize_with = "crate::null_default")]
    pub keeps_on_resume: Vec<String>,
}
