//! One key's value: the pane of a `keyvalue` tab and of the browse preview.

mod edit;
mod rows;
mod tools;

pub(crate) use rows::{cell, shown_text, value_column};

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Subscription, Window, div};
use kira_core::layout::LayoutStore;
use kira_core::settings::SettingsStore;
use kira_core::tabs::store::TabsStore;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::data::{Cursor, Read};
use kira_studio::engine::EngineError;
use kira_studio::objects::Uploads;
use kira_studio::page::{KeyValuePage, Page, RedisType, Strategy};
use kira_studio::path;
use kira_studio::search::Scan;
use kira_studio::view_op::{Move, PagedState, Status};
use kira_ui::controls::{AlertVariant, alert, empty_state};
use kira_ui::list::ListHandle;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

use crate::celleditor::{self, CellPanel, PageStamp, PanelEvent, Selected};
use crate::find::{self, Find, FindHost, find_fields};
use crate::paged::{self, Chrome, NodeKind, PageHost, list_find};
use crate::pager::page_size_of;
use crate::run_state::observe_ops;
use crate::view::{self, patch_tab, say};

pub(crate) const KIND: &str = "keyvalue";

fn state_of(page_size: i64, page_index: i64) -> Json {
    json!({ "pageSize": page_size, "pageIndex": page_index })
}

fn parse(stored: &Json) -> Json {
    let index = stored.get("pageIndex").and_then(Json::as_i64).unwrap_or(0);
    state_of(page_size_of(stored, 100), index.max(0))
}

pub(crate) const TAB: NodeKind = NodeKind {
    kind: KIND,
    icon: "key",
    parse,
    duplicate: |state| state_of(page_size_of(state, 100), 0),
};

/// Where a pane reads: a tab of its own, or the selection of a browse tab.
pub(crate) struct Host {
    /// The id the engine and the cell editor know the pane by.
    pub view_key: String,
    pub connection_id: String,
    pub path: String,
    pub tabs: Entity<TabsStore>,
    /// Where an object pane asks for an upload.
    pub uploads: Entity<Uploads>,
    /// A browse selection: no chrome, no saved page.
    pub preview: bool,
}

pub(crate) struct KeyValuePane {
    host: Host,
    page_index: i64,
    page_size: i64,
    state: PagedState,
    shown: Option<Rc<KeyValuePage>>,
    /// The session the page was read under.
    read_in: Option<i64>,
    list: ListHandle,
    action_error: Option<String>,
    draft: Option<edit::Draft>,
    draft_error: Option<String>,
    draft_subscriptions: Vec<Subscription>,
    saving: bool,
    /// The object body the cell editor holds, waiting for Save.
    object_draft: Option<String>,
    object_error: Option<String>,
    find: Find,
    cell_panel: Entity<CellPanel>,
    layout: Entity<LayoutStore>,
    selected: Option<usize>,
    chrome: Chrome,
    _subscriptions: Vec<Subscription>,
}

impl KeyValuePane {
    pub(crate) fn tab(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        uploads: Entity<Uploads>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let default = SettingsStore::get(cx).data.default_page_size;
        let index = tab.state.get("pageIndex").and_then(Json::as_i64);
        let host = Host {
            view_key: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            uploads,
            preview: false,
        };
        let mut pane = Self::new(host, layout, window, cx);
        pane.page_index = index.map_or(0, |i| i.max(0));
        pane.page_size = page_size_of(&tab.state, default);
        pane.load_if_due(cx);
        pane
    }

    fn new(
        host: Host,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cell_panel = cx.new(|cx| CellPanel::new(host.view_key.clone(), false, window, cx));
        let connections = Connections::shared(cx);
        let find = Find::new(window, cx);
        let mut subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            find.subscribe(window, cx),
            cx.subscribe_in(&cell_panel, window, |view, _, event, _, cx| {
                view.cell_edited(event, cx);
            }),
            SettingsStore::observe(cx),
        ];
        subscriptions.extend(observe_ops(cx));
        Self {
            host,
            page_index: 0,
            page_size: SettingsStore::get(cx).data.default_page_size,
            state: PagedState::default(),
            shown: None,
            read_in: None,
            list: ListHandle::new(),
            action_error: None,
            draft: None,
            draft_error: None,
            draft_subscriptions: Vec::new(),
            saving: false,
            object_draft: None,
            object_error: None,
            find,
            cell_panel,
            layout,
            selected: None,
            chrome: Chrome::new(cx),
            _subscriptions: subscriptions,
        }
    }

    /// The preview of a browse selection, read at `page_size` when one was picked before.
    pub(crate) fn preview(
        host: Host,
        page_size: Option<i64>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut pane = Self::new(host, layout, window, cx);
        pane.page_size = page_size.unwrap_or(pane.page_size);
        pane.load_if_due(cx);
        pane
    }

    pub(crate) fn page_size(&self) -> i64 {
        self.page_size
    }

    /// The shown page no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        self.shown.is_some() && view::outdated(&self.host.connection_id, self.read_in, cx)
    }

    fn load(&mut self, to: Move, cx: &mut Context<Self>) {
        let before = self.page_index;
        self.page_index = to.page_index;
        // The backend keeps reading a superseded request.
        self.stop(cx);
        let op_id = self.state.begin();
        let read = Read {
            op_id: op_id.clone(),
            tab_id: self.host.view_key.clone(),
            connection_id: self.host.connection_id.clone(),
            path: self.host.path.clone(),
            projection: None,
            filter: None,
            sort: None,
            page_size: self.page_size,
            cursor: to.cursor,
        };
        self.send_read(&read, cx, move |view, reply, cx| {
            view.landed(&op_id, before, reply, cx);
        });
    }

    fn landed(
        &mut self,
        op_id: &str,
        before: i64,
        reply: Result<Page, EngineError>,
        cx: &mut Context<Self>,
    ) {
        let error = match reply {
            Ok(Page::KeyValue(page)) => {
                if self.state.apply(op_id, &page.position) {
                    self.selected = None;
                    // A draft belongs to the page it was typed over.
                    self.object_draft = None;
                    self.object_error = None;
                    self.read_in = view::session(&self.host.connection_id, cx);
                    self.shown = Some(Rc::new(page));
                    find::rescan(self, cx);
                }
                None
            }
            Ok(other) => Some(paged::unexpected(&other)),
            Err(error) => Some(error),
        };
        if self.settle(op_id, error) {
            // The page still shown is the one before.
            self.page_index = before;
        }
        self.save(cx);
        cx.notify();
    }

    fn save(&self, cx: &mut Context<Self>) {
        if !self.host.preview {
            let patch = state_of(self.page_size, self.page_index);
            patch_tab(&self.host.tabs, &self.host.view_key, KIND, &patch, cx);
        }
    }

    /// Page one, with the cursor tokens of the old size dropped.
    fn set_page_size(&mut self, size: i64, _: &mut Window, cx: &mut Context<Self>) {
        self.page_size = size;
        self.state.reset_tokens();
        self.save(cx);
        self.load(Move::to(0, size), cx);
    }

    fn next_page(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.state.next(self.page_index, self.page_size) {
            self.load(to, cx);
        }
    }

    fn previous_page(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.state.previous(self.page_index, self.page_size) {
            self.load(to, cx);
        }
    }

    /// Cursor pages have no offset to ask again for, so a re-read starts at page one.
    fn here(&self) -> Move {
        let cursor_paged = self
            .shown
            .as_ref()
            .is_some_and(|p| p.position.strategy != Strategy::Offset);
        if cursor_paged {
            Move {
                page_index: 0,
                cursor: Cursor::Offset(0),
            }
        } else {
            Move::to(self.page_index, self.page_size)
        }
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let (tab_id, path) = (self.host.view_key.clone(), self.host.path.clone());
        self.send_count(&tab_id, &path, None, cx);
    }

    /// Drops the cached results of this key, then reads it again.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let path = self.host.path.clone();
        self.invalidated(&path, cx, |view, cx| view.load(view.here(), cx));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if view::connected(&self.host.connection_id, cx) {
            self.reload(cx);
        } else {
            self.reconnect(cx);
        }
    }

    /// The cell the editor shows for the selected row, under the column the values live in.
    fn selected_cell(&self, cx: &mut App) -> Option<Selected> {
        let page = self.shown.as_ref()?;
        let row = self.selected?;
        if row >= page.row_count {
            return None;
        }
        let name = if page.redis_type == RedisType::String {
            "value".to_owned()
        } else {
            page.fields.text(row).into_owned()
        };
        let data_type = match page.redis_type {
            RedisType::Object => "s3 object field".to_owned(),
            other => format!("redis {}", tools::type_name(other)),
        };
        let column = rows::value_column(name, data_type);
        let value = Some(page.values.text(row).into_owned());
        let mut cell = Selected::of(
            &self.host.connection_id,
            &self.host.path,
            page,
            (row, 1),
            &column,
            value,
        );
        cell.truncated = page.values.is_truncated(row);
        cell.has_primary_key = true;
        cell.stale = self.stale(cx);
        cell.writable = self.editable_body(cx) == Some(row);
        Some(cell)
    }

    fn cell_edited(&mut self, event: &PanelEvent, cx: &mut Context<Self>) {
        let ours = |stamp: &PageStamp| self.shown.as_ref().is_some_and(|p| stamp.is(p));
        match event {
            PanelEvent::Stage { page, value, .. } if ours(page) => {
                self.object_draft = Some(value.clone());
            }
            PanelEvent::Revert { page, .. } if ours(page) => {
                self.object_draft = None;
                self.object_error = None;
            }
            PanelEvent::Stage { .. } | PanelEvent::Revert { .. } => {}
            PanelEvent::Close => self.selected = None,
        }
        cx.notify();
    }

    fn select_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.selected = Some(row);
        cx.notify();
    }

    /// The page rows drawn: all of them, or what the search leaves.
    fn drawn_rows(&self) -> Vec<usize> {
        let count = self.shown.as_ref().map_or(0, |p| p.row_count);
        self.find.drawn(count)
    }

    fn head(&self, cx: &App) -> AnyElement {
        let name = path::tail(&self.host.path).map_or_else(|| self.host.path.clone(), |(_, n)| n);
        let glyph = match self.shown.as_ref().map(|p| p.redis_type) {
            Some(RedisType::Object) => "file",
            _ => "key",
        };
        // The namespaces of a key are part of its name, not of where it sits.
        let segments: Vec<&str> = self.host.path.split('/').collect();
        let container = segments
            .iter()
            .filter(|s| s.starts_with("database:") || s.starts_with("bucket:"));
        let short: Vec<&str> = container.chain(segments.last()).copied().collect();
        let target = mark("keyvalue-target", div().child(text(name))).into_any_element();
        view::view_head(
            &self.host.connection_id,
            &short.join("/"),
            glyph,
            vec![target],
            cx,
        )
    }

    fn errors(&self) -> impl Iterator<Item = gpui::Div> {
        let read = self.state.error.as_ref().map(|e| e.message.clone());
        paged::error_strips([
            ("keyvalue-error", read),
            ("keyvalue-action-error", self.action_error.clone()),
        ])
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !view::connected(&self.host.connection_id, cx) && self.shown.is_none() {
            let panel = view::disconnected_panel(
                "keyvalue-reconnect-load",
                self.chrome.reconnecting,
                Self::reconnect,
                cx,
            );
            return mark("keyvalue-reconnect", div().size_full().child(panel)).into_any_element();
        }
        let mut body = div().flex().flex_col().size_full();
        if !self.host.preview && self.stale(cx) {
            body = body.child(view::stale_strip(
                "keyvalue-stale",
                "keyvalue-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.chrome.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        let selected = self.selected_cell(cx);
        self.cell_panel
            .update(cx, |panel, cx| panel.show(selected, window, cx));
        let list = body
            .children(self.badges(cx))
            .child(self.toolbar(cx))
            .children(self.errors())
            .children(find::bar(self, cx))
            .children(self.too_large(cx))
            .children(self.pending_strip(cx))
            .child(div().flex_1().min_h_0().child(self.table(cx)))
            .children(self.draft_popover(cx));
        celleditor::dock(list.into_any_element(), &self.cell_panel, &self.layout, cx)
    }

    /// An object past the single-row limit lists no body.
    fn too_large(&self, cx: &App) -> Option<AnyElement> {
        let page = self.shown.as_ref()?;
        let size = page.memory_bytes?;
        let has_body = (0..page.row_count).any(|i| page.fields.bytes(i) == b"Body");
        if page.redis_type != RedisType::Object || has_body {
            return None;
        }
        let size = kira_i18n::format::bytes(size);
        let limit = kira_i18n::format::bytes(f64::from(SINGLE_ROW_MAX_BYTES));
        let args = [
            ("size", size.as_str().into()),
            ("limit", limit.as_str().into()),
        ];
        let message = view::say_with(studio::KEY_VALUE_TOO_LARGE_DESCRIPTION, &args, cx);
        let strip = alert(AlertVariant::Warn).strip(true).child(text(message));
        Some(mark("keyvalue-object-too-large", strip).into_any_element())
    }

    fn loading_panel(&self, cx: &App) -> AnyElement {
        let title = match self.shown {
            Some(_) => say(studio::KEY_VALUE_NO_DATA_EMPTY, cx),
            None => say(common::STATE_LOADING_LOADING, cx),
        };
        empty_state(title)
            .icon("database")
            .loading(self.shown.is_none())
            .fill(true)
            .into_any_element()
    }
}

/// The largest object one row holds.
const SINGLE_ROW_MAX_BYTES: i32 = 4 * 1024 * 1024;

impl PageHost for KeyValuePane {
    fn connection(&self) -> &str {
        &self.host.connection_id
    }

    fn paged_state(&mut self) -> &mut PagedState {
        &mut self.state
    }

    fn chrome(&mut self) -> &mut Chrome {
        &mut self.chrome
    }

    fn forget_page(&mut self) {
        self.shown = None;
    }

    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let idle = self.state.status == Status::Idle;
        if idle
            && self.shown.is_none()
            && self.chrome.loading.is_none()
            && view::connected(&self.host.connection_id, cx)
        {
            self.load(Move::to(self.page_index, self.page_size), cx);
        }
        cx.notify();
    }
}

impl FindHost for KeyValuePane {
    const PREFIX: &'static str = "keyvalue-";

    find_fields!();

    fn find_rows(&self) -> Option<usize> {
        self.shown.as_ref().map(|p| p.row_count)
    }

    fn find_step(&self, scan: &mut Scan) {
        if let Some(page) = &self.shown {
            scan.step(page.row_count, 2, |row, column| {
                let chunk = if column == 0 {
                    &page.fields
                } else {
                    &page.values
                };
                (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
            });
        }
    }

    list_find!();
}

impl Render for KeyValuePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = !self.host.preview;
        paged::keys(
            self,
            tab,
            |view: &mut Self, _, cx| view.refresh(cx),
            window,
            cx,
        );
        let mut root = div()
            .key_context("KiraView")
            .track_focus(&self.chrome.root_focus)
            .flex()
            .flex_col()
            .size_full();
        if tab {
            root = root.child(self.head(cx)).child(self.chrome_bar(cx));
        }
        let body = self.body(window, cx);
        let root = root.child(div().flex_1().min_h_0().flex().flex_col().child(body));
        let pane = mark("keyvalue-pane", root);
        if !tab {
            return pane.into_any_element();
        }
        let view = div().size_full().child(pane);
        mark("keyvalue-view", view)
            .data("path", self.host.path.clone())
            .into_any_element()
    }
}
