//! What a caller asks of a tab it has just opened. The tab's view takes its requests when it is
//! built and whenever one arrives, so it does not matter which of the two comes first.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Global};
use kira_wire::model::SortSpec;

#[derive(Clone, Debug, PartialEq)]
pub enum TabRequest {
    /// Count the rows or documents.
    Count,
    /// Run a saved filter.
    Apply {
        filter: Option<String>,
        sort: Option<SortSpec>,
    },
    /// Show this column too; nothing to do when every column shows.
    Project(String),
    /// Sort by this column, ascending.
    Sort(String),
}

#[derive(Default)]
pub struct TabRequests(HashMap<String, Vec<TabRequest>>);

impl Global for TabRequests {}

pub fn request(tab_id: &str, asked: TabRequest, cx: &mut App) {
    cx.default_global::<TabRequests>();
    cx.update_global::<TabRequests, _>(|held, _| {
        held.0.entry(tab_id.to_owned()).or_default().push(asked);
    });
}

/// The requests waiting for a tab. Leaves the global untouched when none wait, so an observer that
/// calls this does not wake itself.
pub fn take(tab_id: &str, cx: &mut App) -> Vec<TabRequest> {
    let waiting = cx
        .try_global::<TabRequests>()
        .is_some_and(|held| held.0.contains_key(tab_id));
    if !waiting {
        return Vec::new();
    }
    cx.update_global::<TabRequests, _>(|held, _| held.0.remove(tab_id).unwrap_or_default())
}
