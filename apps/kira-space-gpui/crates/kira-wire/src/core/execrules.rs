use serde::{Deserialize, Serialize};

use crate::execcmd;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Rule {
    pub action: execcmd::Action,
    pub tool: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub verbs: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub targets: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub effects: Vec<String>,
}
