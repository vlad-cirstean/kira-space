//! The views of a window's tabs, built by their slices at first show and dropped with the tab.

use std::collections::HashMap;

use gpui::{AnyView, App, Window};

use crate::slices::{SliceWindow, Slices};

#[derive(Default)]
pub struct TabViews(HashMap<String, AnyView>);

impl TabViews {
    /// The view of the visible workspace's active tab.
    pub fn active(
        &mut self,
        slices: &Slices,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let key = win.stores.workspace.read(cx).visible_workspace(cx);
        let store = win.stores.tabs.read(cx);
        self.0.retain(|id, _| store.tab(id).is_some());
        let tab = store.tab(store.active_id(&key)?)?.clone();
        if let Some(view) = self.0.get(&tab.id) {
            return Some(view.clone());
        }
        let view = slices.tab_view(&tab, win, window, cx)?;
        self.0.insert(tab.id, view.clone());
        Some(view)
    }
}
