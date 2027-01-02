use serde::{Deserialize, Serialize};

use crate::configfs;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FormArgs {
    pub file: String,
    pub text: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub edits: Vec<configfs::Edit>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileItem {
    pub file: String,
    pub path: String,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<configfs::ViewProblem>,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
    pub repo: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ListView {
    pub dir: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub files: Vec<FileItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct FileArgs {
    pub path: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct SaveArgs {
    pub path: String,
    pub file: String,
    pub text: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileView {
    pub file: String,
    #[serde(rename = "filePath")]
    pub file_path: String,
    pub path: String,
    pub text: String,
    pub hash: String,
    pub exists: bool,
    #[serde(deserialize_with = "crate::required")]
    pub problem: Option<configfs::ViewProblem>,
    #[serde(rename = "lastGood")]
    pub last_good: bool,
    pub editable: bool,
}
