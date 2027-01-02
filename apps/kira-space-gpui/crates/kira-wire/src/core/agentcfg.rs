use serde::{Deserialize, Serialize};

use crate::configfs;
use crate::harness;
use crate::secrets;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ServerList {
    pub source: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub servers: Vec<harness::UserServer>,
}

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
#[serde(default)]
pub struct SetSecretArgs {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct DeleteSecretArgs {
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SecretView {
    pub name: String,
    pub set: bool,
    pub referenced: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileText {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EnvText {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ProviderView {
    pub id: String,
    pub label: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<FileText>,
    #[serde(deserialize_with = "crate::null_default")]
    pub env: Vec<EnvText>,
    #[serde(deserialize_with = "crate::null_default")]
    pub notes: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub kira: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct View {
    pub file: String,
    pub path: String,
    pub text: String,
    pub hash: String,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<configfs::ViewProblem>,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
    pub editable: bool,
    pub folder: String,
    pub exists: bool,
    #[serde(rename = "maxBytes")]
    pub max_bytes: i64,
    pub storage: secrets::Status,
    #[serde(deserialize_with = "crate::null_default")]
    pub secrets: Vec<SecretView>,
    #[serde(deserialize_with = "crate::null_default")]
    pub providers: Vec<ProviderView>,
}
