use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PortFile {
    pub role: String,
    pub path: String,
    pub exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PortProvider {
    pub id: String,
    pub label: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<PortFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct BackupsArgs {
    pub provider: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Backup {
    pub role: String,
    pub target: String,
    pub file: String,
    pub taken: String,
    pub size: i64,
    pub restorable: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestoreArgs {
    pub provider: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ExportFile {
    pub role: String,
    pub path: String,
    pub exists: bool,
    pub changed: bool,
    pub before: String,
    pub after: String,
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ExportServer {
    pub name: String,
    pub action: String,
    pub transport: String,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Skipped {
    pub what: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ExportPreview {
    pub token: String,
    pub provider: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<ExportFile>,
    #[serde(deserialize_with = "crate::null_default")]
    pub servers: Vec<ExportServer>,
    #[serde(rename = "envNames", deserialize_with = "crate::null_default")]
    pub env_names: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub skipped: Vec<Skipped>,
    #[serde(deserialize_with = "crate::null_default")]
    pub notes: Vec<String>,
    #[serde(rename = "cliMissing")]
    pub cli_missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExportPreviewArgs {
    pub provider: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExportApplyArgs {
    pub token: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<String>,
    pub servers: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Source {
    pub role: String,
    pub path: String,
    pub exists: bool,
    pub problem: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct SecretSlot {
    pub name: String,
    pub field: String,
    pub reuse: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub source: String,
    pub state: String,
    pub reason: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub modes: Vec<String>,
    pub text: String,
    pub current: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub secrets: Vec<SecretSlot>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ImportPreview {
    pub token: String,
    pub provider: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub sources: Vec<Source>,
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<Item>,
    #[serde(deserialize_with = "crate::null_default")]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ImportPreviewArgs {
    pub provider: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ImportSelection {
    pub id: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ImportApplyArgs {
    pub token: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<ImportSelection>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ServerResult {
    pub name: String,
    pub outcome: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PortResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub written: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub backups: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub servers: Vec<ServerResult>,
    #[serde(deserialize_with = "crate::null_default")]
    pub secrets: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct CancelArgs {
    pub token: String,
}
