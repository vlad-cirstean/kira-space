//! Data views of a connection: the grid and the SQL console.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_editor as _;
use kira_query as _;
use serde as _;

pub mod console;
mod grid;
mod view;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Entity, Global, Window, WindowId};
use kira_core::commands::Registration;
use kira_core::slices::{Slice, SliceWindow};
use kira_core::tabs::TabKind;
use kira_core::tabs::store::TabsStore;
use kira_wire::model::TabRecord;

/// The tab store of each window, for the views a tab opens.
#[derive(Default)]
struct Windows(HashMap<WindowId, Entity<TabsStore>>);

impl Global for Windows {}

pub struct DataSlice;

impl Slice for DataSlice {
    fn name(&self) -> &'static str {
        "data"
    }

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        vec![Rc::new(grid::DataKind), Rc::new(console::ConsoleKind)]
    }

    fn register_commands(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Registration> {
        kira_studio::stream::install(cx);
        let id = window.window_handle().window_id();
        cx.default_global::<Windows>()
            .0
            .insert(id, win.stores.tabs.clone());
        Vec::new()
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        _: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let id = window.window_handle().window_id();
        let tabs = cx.try_global::<Windows>()?.0.get(&id)?.clone();
        match tab.kind.as_str() {
            grid::KIND => Some(
                cx.new(|cx| grid::DataView::new(tab, tabs, window, cx))
                    .into(),
            ),
            console::KIND => Some(
                cx.new(|cx| console::ConsoleView::new(tab, tabs, window, cx))
                    .into(),
            ),
            _ => None,
        }
    }
}
