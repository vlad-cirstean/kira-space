//! Request tabs: opening them, and keeping the bound ones in step with the collections.

use std::collections::{HashMap, HashSet};

use gpui::{App, Entity};
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_wire::Json;
use serde::Serialize;
use serde_json::json;

pub(crate) const HTTP: &str = "http-request";
pub(crate) const GRPC: &str = "grpc-request";

/// `state` of `Null` takes the kind's default. Always a new tab: a request has no target to reuse.
pub(crate) fn open(tabs: &Entity<TabsStore>, kind: &str, state: Json, cx: &mut App) {
    let tab = OpenTab {
        kind: kind.to_owned(),
        connection_id: None,
        path: "request".to_owned(),
        state,
        workspace_id: None,
        reuse: false,
        preview: false,
        preview_cohort: false,
        replace: None,
    };
    tabs.update(cx, |tabs, cx| {
        tabs.open(tab, cx);
    });
}

/// The saved item a request tab is bound to.
fn item_of(state: &Json) -> Option<&str> {
    state.get("itemId").and_then(Json::as_str)
}

fn bound(tabs: &Entity<TabsStore>, cx: &App) -> Vec<(String, String, Json)> {
    tabs.read(cx)
        .tabs()
        .iter()
        .filter(|t| t.kind == HTTP || t.kind == GRPC)
        .map(|t| (t.id.clone(), t.kind.clone(), t.state.clone()))
        .collect()
}

/// Activates the tab already bound to `item_id`; `false` when there is none.
pub(crate) fn activate_bound(
    tabs: &Entity<TabsStore>,
    kind: &str,
    item_id: &str,
    cx: &mut App,
) -> bool {
    let found = bound(tabs, cx)
        .into_iter()
        .find(|(_, k, state)| k == kind && item_of(state) == Some(item_id));
    let Some((id, _, _)) = found else {
        return false;
    };
    tabs.update(cx, |tabs, cx| tabs.activate(&id, cx));
    true
}

/// Opens `saved` bound to its item; the kind's parser fills what the saved request lacks.
pub(crate) fn open_saved<R: Serialize>(
    tabs: &Entity<TabsStore>,
    kind: &str,
    item_id: &str,
    name: &str,
    saved: &R,
    cx: &mut App,
) -> serde_json::Result<()> {
    let mut state = serde_json::to_value(saved)?;
    if !state.is_object() {
        state = json!({});
    }
    state["itemId"] = item_id.into();
    state["name"] = name.into();
    open(tabs, kind, state, cx);
    Ok(())
}

fn patch(tabs: &Entity<TabsStore>, id: &str, kind: &str, change: &Json, cx: &mut App) {
    tabs.update(cx, |tabs, cx| {
        tabs.patch_tab_state(id, kind, change, false, cx);
    });
}

/// A rename elsewhere arrives only as a new tree: bound tabs follow it, or a save would write the
/// old name back. An orphan keeps its last name.
pub(crate) fn sync_names(tabs: &Entity<TabsStore>, names: &HashMap<&str, &str>, cx: &mut App) {
    for (id, kind, state) in bound(tabs, cx) {
        let next = item_of(&state).and_then(|item| names.get(item).copied());
        if let Some(next) = next
            && state.get("name").and_then(Json::as_str) != Some(next)
        {
            patch(tabs, &id, &kind, &json!({ "name": next }), cx);
        }
    }
}

/// A move into another collection file makes new rows: tabs bound to a moved row follow.
pub(crate) fn remap(tabs: &Entity<TabsStore>, moved: &HashMap<String, String>, cx: &mut App) {
    for (id, kind, state) in bound(tabs, cx) {
        let item = item_of(&state);
        let next = item.and_then(|item| moved.get(item));
        if let Some(next) = next
            && item != Some(next.as_str())
        {
            patch(tabs, &id, &kind, &json!({ "itemId": next }), cx);
        }
    }
}

pub(crate) fn has_open(tabs: &Entity<TabsStore>, items: &HashSet<String>, cx: &App) -> bool {
    bound(tabs, cx)
        .iter()
        .any(|(_, _, state)| item_of(state).is_some_and(|item| items.contains(item)))
}
