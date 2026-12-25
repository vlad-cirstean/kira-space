//! Data views of a connection: the grid and the SQL console.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_editor as _;
use serde as _;

mod browse;
mod celleditor;
mod committed;
pub mod console;
mod date_picker;
mod definition;
mod dirty;
mod doc_list;
mod documents;
mod field_sample;
mod filter_history;
mod find;
mod grid;
mod keyvalue;
mod objects;
mod paged;
mod pager;
mod proof;
mod result_grid;
mod saved_row;
mod stream;
mod text_find;
mod view;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Entity, Global, WeakEntity, Window, WindowId};
use kira_core::actions::Actions;
use kira_core::actions::RerunStatements;
use kira_core::commands::Registration;
use kira_core::slices::{PreparedOpener, Slice, SliceWindow};
use kira_core::tabs::OpenTab;
use kira_core::tabs::TabKind;
use kira_core::tabs::store::TabsStore;
use kira_core::windows::WindowRole;
use kira_studio::objects::Uploads;
use kira_studio::sql::OpenSchema;
use kira_wire::model::TabRecord;
use kira_wire::prepared;

/// The tab store of each window, for the views a tab opens.
#[derive(Default)]
struct Windows(HashMap<WindowId, Entity<TabsStore>>);

impl Global for Windows {}

/// Each window's "Schema (DDL)" holder, for the request to open it.
#[derive(Default)]
struct SchemaHosts(HashMap<WindowId, WeakEntity<console::SchemaHost>>);

impl Global for SchemaHosts {}

/// The statements a console opened by Re-run has still to run, by tab.
#[derive(Default)]
struct Reruns(HashMap<String, String>);

impl Global for Reruns {}

pub struct DataSlice;

/// A new console tab of the item's connection holding its text.
fn open_prepared_sql(item: prepared::Item, win: &SliceWindow, _: &mut Window, cx: &mut App) {
    win.stores
        .mode
        .update(cx, |mode, cx| mode.set_mode("studio", cx));
    let tab = OpenTab {
        kind: console::KIND.to_owned(),
        connection_id: Some(item.connection_id),
        path: item.path,
        state: kira_wire::Json::Null,
        workspace_id: None,
        reuse: false,
        preview: false,
        preview_cohort: false,
        replace: None,
    };
    win.stores.tabs.update(cx, |tabs, cx| {
        let opened = tabs.open(tab, cx);
        let patch = serde_json::json!({ "text": item.text });
        tabs.patch_tab_state(&opened.id, console::KIND, &patch, false, cx);
    });
}

impl Slice for DataSlice {
    fn name(&self) -> &'static str {
        "data"
    }

    fn prepared_openers(&self) -> Vec<(prepared::Kind, PreparedOpener)> {
        vec![(prepared::Kind::SQL, Rc::new(open_prepared_sql))]
    }

    fn tab_kinds(&self) -> Vec<Rc<dyn TabKind>> {
        vec![
            Rc::new(grid::DataKind),
            Rc::new(console::ConsoleKind),
            Rc::new(definition::DefinitionKind),
            Rc::new(documents::DocumentKind),
            Rc::new(keyvalue::TAB),
            Rc::new(browse::BrowseKind),
            Rc::new(stream::TAB),
        ]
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
        let schema = Actions::serve::<OpenSchema>(
            window,
            move |action, window, cx| {
                let host = cx.try_global::<SchemaHosts>().and_then(|h| h.0.get(&id));
                if let Some(host) = host.and_then(WeakEntity::upgrade) {
                    console::open_schema(&host, action.connection_id, window, cx);
                }
            },
            cx,
        );
        let (tabs, mode) = (win.stores.tabs.clone(), win.stores.mode.clone());
        let rerun = Actions::serve::<RerunStatements>(
            window,
            move |action, _, cx| {
                mode.update(cx, |mode, cx| mode.set_mode("studio", cx));
                let tab = OpenTab {
                    kind: console::KIND.to_owned(),
                    connection_id: Some(action.connection_id),
                    path: action.path,
                    state: kira_wire::Json::Null,
                    workspace_id: None,
                    reuse: false,
                    preview: false,
                    preview_cohort: false,
                    replace: None,
                };
                let opened = tabs.update(cx, |tabs, cx| tabs.open(tab, cx));
                cx.default_global::<Reruns>()
                    .0
                    .insert(opened.id, action.command);
            },
            cx,
        );
        vec![schema, rerun]
    }

    fn window_content(&self, win: &SliceWindow, _: &mut Window, cx: &mut App) -> Option<AnyView> {
        (win.role(cx) == WindowRole::Proof).then(|| proof::window_content(win, cx))
    }

    fn window_hosts(&self, win: &SliceWindow, window: &mut Window, cx: &mut App) -> Vec<AnyView> {
        let host = cx.new(|cx| console::SchemaHost::new(window, cx));
        let id = window.window_handle().window_id();
        cx.default_global::<SchemaHosts>()
            .0
            .insert(id, host.downgrade());
        let uploads = Uploads::of(&win.key, cx);
        let tabs = win.stores.tabs.clone();
        let upload = cx.new(|cx| objects::UploadHost::new(uploads, tabs, window, cx));
        vec![host.into(), upload.into()]
    }

    fn tab_view(
        &self,
        tab: &TabRecord,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        let id = window.window_handle().window_id();
        let tabs = cx.try_global::<Windows>()?.0.get(&id)?.clone();
        match tab.kind.as_str() {
            definition::KIND => Some(
                cx.new(|cx| definition::DefinitionView::new(tab, tabs, window, cx))
                    .into(),
            ),
            grid::KIND => Some(
                cx.new(|cx| grid::DataView::new(tab, tabs, win.stores.layout.clone(), window, cx))
                    .into(),
            ),
            documents::KIND => Some(
                cx.new(|cx| documents::DocumentView::new(tab, tabs, window, cx))
                    .into(),
            ),
            keyvalue::KIND => Some(
                cx.new(|cx| {
                    let layout = win.stores.layout.clone();
                    let uploads = Uploads::of(&win.key, cx);
                    keyvalue::KeyValuePane::tab(tab, tabs, uploads, layout, window, cx)
                })
                .into(),
            ),
            stream::KIND => Some(
                cx.new(|cx| {
                    let layout = win.stores.layout.clone();
                    stream::StreamView::new(tab, tabs, layout, window, cx)
                })
                .into(),
            ),
            browse::KIND => Some(
                cx.new(|cx| {
                    let layout = win.stores.layout.clone();
                    let uploads = Uploads::of(&win.key, cx);
                    browse::BrowseView::new(tab, tabs, uploads, layout, window, cx)
                })
                .into(),
            ),
            console::KIND => {
                let pending = cx
                    .try_global::<Reruns>()
                    .is_some_and(|r| r.0.contains_key(&tab.id))
                    .then(|| cx.global_mut::<Reruns>().0.remove(&tab.id))
                    .flatten();
                let view = cx.new(|cx| {
                    console::ConsoleView::new(tab, tabs, win.stores.layout.clone(), window, cx)
                });
                if let Some(command) = pending {
                    view.update(cx, |view, cx| view.rerun(&command, cx));
                }
                Some(view.into())
            }
            _ => None,
        }
    }
}
