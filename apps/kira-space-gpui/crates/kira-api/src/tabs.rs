//! Request tabs: opening them, and keeping the bound ones in step with the collections.

use kira_studio::api::request::HttpState;
use kira_wire::model::SavedRequest;
use std::collections::{HashMap, HashSet};

use gpui::{App, Entity};
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_wire::Json;
use kira_wire::model::CollectionItem;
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

/// A request tab, without the rest of its state: a saved body can be large.
struct Bound {
    id: String,
    kind: String,
    item: Option<String>,
    name: Option<String>,
}

fn bound(tabs: &Entity<TabsStore>, cx: &App) -> Vec<Bound> {
    let text = |state: &Json, key: &str| state.get(key).and_then(Json::as_str).map(str::to_owned);
    tabs.read(cx)
        .tabs()
        .iter()
        .filter(|t| t.kind == HTTP || t.kind == GRPC)
        .map(|t| Bound {
            id: t.id.clone(),
            kind: t.kind.clone(),
            item: text(&t.state, "itemId"),
            name: text(&t.state, "name"),
        })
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
        .find(|b| b.kind == kind && b.item.as_deref() == Some(item_id));
    let Some(found) = found else {
        return false;
    };
    tabs.update(cx, |tabs, cx| tabs.activate(&found.id, cx));
    true
}

/// Opens an HTTP request bound to its item, with the whole tab state built now.
pub(crate) fn open_saved_http(
    tabs: &Entity<TabsStore>,
    item_id: &str,
    name: &str,
    saved: &SavedRequest,
    cx: &mut App,
) -> serde_json::Result<()> {
    let mut state = HttpState::default();
    state.load(saved);
    state.item_id = Some(item_id.to_owned());
    name.clone_into(&mut state.name);
    open(tabs, HTTP, serde_json::to_value(&state)?, cx);
    Ok(())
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
pub(crate) fn sync_names(tabs: &Entity<TabsStore>, items: &[CollectionItem], cx: &App) -> Renames {
    bound(tabs, cx)
        .into_iter()
        .filter_map(|b| {
            let item = items
                .iter()
                .find(|i| Some(i.id.as_str()) == b.item.as_deref())?;
            (b.name.as_deref() != Some(item.name.as_str()))
                .then(|| (b.id, b.kind, item.name.clone()))
        })
        .collect()
}

/// Tab id, kind and new name.
pub(crate) type Renames = Vec<(String, String, String)>;

pub(crate) fn rename(tabs: &Entity<TabsStore>, renames: Renames, cx: &mut App) {
    for (id, kind, name) in renames {
        patch(tabs, &id, &kind, &json!({ "name": name }), cx);
    }
}

/// A move into another collection file makes new rows: tabs bound to a moved row follow.
pub(crate) fn remap(tabs: &Entity<TabsStore>, moved: &HashMap<String, String>, cx: &mut App) {
    for b in bound(tabs, cx) {
        let next = b.item.as_ref().and_then(|item| moved.get(item));
        if let Some(next) = next
            && b.item.as_ref() != Some(next)
        {
            patch(tabs, &b.id, &b.kind, &json!({ "itemId": next }), cx);
        }
    }
}

pub(crate) fn has_open(tabs: &Entity<TabsStore>, items: &HashSet<String>, cx: &App) -> bool {
    bound(tabs, cx)
        .iter()
        .any(|b| b.item.as_ref().is_some_and(|item| items.contains(item)))
}
