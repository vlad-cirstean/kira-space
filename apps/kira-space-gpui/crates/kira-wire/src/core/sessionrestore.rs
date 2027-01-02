use serde::{Deserialize, Serialize};

use crate::ade;
use crate::adewire;
use crate::docker;
use crate::scriptruns;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct State {
    pub open: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub scripts: Vec<scriptruns::RestoreItem>,
    pub docker: docker::RestoreState,
    #[serde(deserialize_with = "crate::null_default")]
    pub agents: Vec<ade::AgentItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DockerChoice {
    #[serde(rename = "engineId")]
    pub engine_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct Args {
    #[serde(deserialize_with = "crate::null_default")]
    pub scripts: Vec<scriptruns::RestoreChoice>,
    pub docker: Option<DockerChoice>,
    #[serde(deserialize_with = "crate::null_default")]
    pub agents: Vec<ade::AgentChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AgentResult {
    pub id: String,
    #[serde(deserialize_with = "crate::required")]
    pub launch: Option<adewire::Launch>,
    pub code: String,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Result {
    #[serde(deserialize_with = "crate::null_default")]
    pub scripts: Vec<scriptruns::RestoreOutcome>,
    #[serde(deserialize_with = "crate::required")]
    pub docker: Option<docker::RestoreResult>,
    #[serde(deserialize_with = "crate::null_default")]
    pub agents: Vec<AgentResult>,
}
