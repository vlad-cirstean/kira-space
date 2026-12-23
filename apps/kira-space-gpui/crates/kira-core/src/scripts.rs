//! Custom scripts: the run files' snapshot, replaced whole by each push so a file edited in an
//! editor shows in every window, and the optimistic order while a reorder saves.

use gpui::{App, Context};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    CUSTOM_SCRIPTS_SERVICE_LIST, CUSTOM_SCRIPTS_SERVICE_REORDER,
    CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS,
};
use kira_wire::channels::CUSTOM_SCRIPTS_CHANGED;
use kira_wire::scripts::{Collection, CustomScript, ReorderArgs, ReorderCollectionsArgs, Snapshot};

/// Puts the listed items in `keys` order at the positions the listed items already hold. A key
/// with no item is skipped.
pub fn place_ordered<T: Clone>(list: &[T], keys: &[String], key_of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut queue = keys
        .iter()
        .filter_map(|k| list.iter().find(|x| key_of(x) == k))
        .cloned();
    let listed: Vec<&str> = keys
        .iter()
        .filter(|k| list.iter().any(|x| key_of(x) == k.as_str()))
        .map(String::as_str)
        .collect();
    list.iter()
        .map(|x| {
            if listed.contains(&key_of(x)) {
                queue.next().unwrap_or_else(|| x.clone())
            } else {
                x.clone()
            }
        })
        .collect()
}

#[derive(Default)]
pub struct CustomScripts {
    snapshot: Option<Hydrated<Snapshot>>,
    /// Order shown while a reorder saves; dropped when its call ends.
    pending_scripts: Option<Vec<String>>,
    pending_collections: Option<Vec<String>>,
    pub error: Option<String>,
}

impl CustomScripts {
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.snapshot = Some(hydrate(
            CUSTOM_SCRIPTS_CHANGED,
            CUSTOM_SCRIPTS_SERVICE_LIST,
            [],
            cx,
        ));
    }

    fn value<'a>(&'a self, cx: &'a App) -> Option<&'a Snapshot> {
        self.snapshot
            .as_ref()
            .and_then(|s| s.state(cx).value.as_ref())
    }

    pub fn dir<'a>(&'a self, cx: &'a App) -> &'a str {
        self.value(cx).map_or("", |s| s.dir.as_str())
    }

    pub fn scripts(&self, cx: &App) -> Vec<CustomScript> {
        let list = self.value(cx).map_or(&[][..], |s| s.scripts.as_slice());
        match &self.pending_scripts {
            Some(ids) => place_ordered(list, ids, |s| s.id.as_str()),
            None => list.to_vec(),
        }
    }

    pub fn collections(&self, cx: &App) -> Vec<Collection> {
        let list = self.value(cx).map_or(&[][..], |s| s.collections.as_slice());
        match &self.pending_collections {
            Some(names) => place_ordered(list, names, |c| c.name.as_str()),
            None => list.to_vec(),
        }
    }

    /// Shows the new order at once; a refused save drops it and keeps the error.
    pub fn reorder_scripts(&mut self, collection: &str, ids: Vec<String>, cx: &mut Context<Self>) {
        self.pending_scripts = Some(ids.clone());
        let call = client::call(
            CUSTOM_SCRIPTS_SERVICE_REORDER,
            (ReorderArgs {
                collection: collection.to_owned(),
                ids,
            },),
            cx,
        );
        self.settle(call, |this| this.pending_scripts = None, cx);
    }

    pub fn reorder_collections(&mut self, names: Vec<String>, cx: &mut Context<Self>) {
        self.pending_collections = Some(names.clone());
        let call = client::call(
            CUSTOM_SCRIPTS_SERVICE_REORDER_COLLECTIONS,
            (ReorderCollectionsArgs { names },),
            cx,
        );
        self.settle(call, |this| this.pending_collections = None, cx);
    }

    fn settle(
        &mut self,
        call: kira_backend::Call<()>,
        clear: impl FnOnce(&mut Self) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                clear(this);
                if let Err(error) = result {
                    this.error = Some(error_text(&error));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn listed_items_take_the_new_order_at_their_old_slots() {
        let list = keys(&["a", "x", "b", "y", "c"]);
        let out = place_ordered(&list, &keys(&["c", "a", "b"]), |s| s.as_str());
        assert_eq!(out, keys(&["c", "x", "a", "y", "b"]));
    }

    #[test]
    fn unknown_keys_are_skipped() {
        let list = keys(&["a", "b"]);
        let out = place_ordered(&list, &keys(&["b", "gone", "a"]), |s| s.as_str());
        assert_eq!(out, keys(&["b", "a"]));
    }
}
