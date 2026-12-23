//! What a repository view keeps across restarts. A value of another shape is dropped whole.

use serde::{Deserialize, Serialize};

use crate::graph::geometry::{DEFAULT_LANE_CAP, graph_column_width};
use crate::search::SearchScope;

pub const VIEW_STATE_VERSION: u32 = 8;
pub const DEFAULT_DETAIL_WIDTH: f32 = 380.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnWidths {
    pub author: f32,
    pub date: f32,
    pub graph: f32,
}

impl Default for ColumnWidths {
    fn default() -> Self {
        Self {
            author: 140.0,
            date: 152.0,
            graph: graph_column_width(DEFAULT_LANE_CAP),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateFormat {
    #[default]
    Relative,
    Absolute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileListMode {
    #[default]
    Tree,
    Flat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewState {
    version: u32,
    pub repo_id: Option<String>,
    pub loaded_rows: u32,
    pub detail_open: bool,
    pub scroll_row: u32,
    pub selected_sha: Option<String>,
    pub column_widths: ColumnWidths,
    pub date_format: DateFormat,
    pub detail_width: f32,
    pub file_list_mode: FileListMode,
    pub search_case_sensitive: bool,
    pub search_whole_word: bool,
    pub search_regex: bool,
    pub search_scope: SearchScope,
    pub search_open: bool,
    pub collapse_branches: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            version: VIEW_STATE_VERSION,
            repo_id: None,
            loaded_rows: 0,
            detail_open: false,
            scroll_row: 0,
            selected_sha: None,
            column_widths: ColumnWidths::default(),
            date_format: DateFormat::default(),
            detail_width: DEFAULT_DETAIL_WIDTH,
            file_list_mode: FileListMode::default(),
            search_case_sensitive: false,
            search_whole_word: false,
            search_regex: false,
            search_scope: SearchScope::Both,
            search_open: false,
            collapse_branches: true,
        }
    }
}

impl ViewState {
    pub fn parse(raw: &serde_json::Value) -> Option<Self> {
        Self::deserialize(raw)
            .ok()
            .filter(|state| state.version == VIEW_STATE_VERSION)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_blob_of_another_shape_is_dropped_whole() {
        let stored = serde_json::to_value(ViewState::default()).expect("json");
        assert_eq!(ViewState::parse(&stored), Some(ViewState::default()));
        let mut old = stored.clone();
        old["version"] = json!(7);
        assert_eq!(ViewState::parse(&old), None);
        for missing in ["collapseBranches", "searchOpen"] {
            let mut partial = stored.clone();
            partial.as_object_mut().expect("object").remove(missing);
            assert_eq!(ViewState::parse(&partial), None, "{missing}");
        }
        let mut partial = stored.clone();
        partial["columnWidths"] = json!({ "author": 1, "date": 2 });
        assert_eq!(ViewState::parse(&partial), None);
        let mut extra = stored;
        extra["columnWidths"]["sha"] = json!(80);
        assert!(ViewState::parse(&extra).is_some());
    }
}
