use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FoundPath {
    pub path: String,
    pub dir: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FoundPaths {
    #[serde(deserialize_with = "crate::null_default")]
    pub paths: Vec<FoundPath>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Match {
    pub line: i64,
    pub column: i64,
    #[serde(rename = "endColumn")]
    pub end_column: i64,
    pub preview: String,
    #[serde(rename = "previewMatchStart")]
    pub preview_match_start: i64,
    #[serde(rename = "previewMatchEnd")]
    pub preview_match_end: i64,
    #[serde(rename = "truncatedStart")]
    pub truncated_start: bool,
    #[serde(rename = "truncatedEnd")]
    pub truncated_end: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct FileMatches {
    pub path: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub matches: Vec<Match>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Stats {
    #[serde(rename = "filesScanned")]
    pub files_scanned: i64,
    #[serde(rename = "filesMatched")]
    pub files_matched: i64,
    #[serde(rename = "filesSkipped")]
    pub files_skipped: i64,
    pub matches: i64,
    pub truncated: bool,
}
