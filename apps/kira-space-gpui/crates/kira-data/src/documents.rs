//! The document tab of a collection: a paged list of documents, each a tree.

mod edit;
mod menu;
mod projection;
mod tools;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Entity, FocusHandle, Pixels, Point, ScrollStrategy,
    SharedString, Subscription, Task, Window, div,
};
use gpui_component::input::InputState;
use kira_core::clock::Clock;
use kira_core::commands::Registration;
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::oplog::OpLog;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::ShortcutId;
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{Redraw, TabIcon, TabKind};
use kira_core::view::overlays::open_menu;
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::data::{self, Read, Scope};
use kira_studio::document;
use kira_studio::engine::EngineError;
use kira_studio::page::{DocumentPage, Page, Strategy};
use kira_studio::search::Scan;
use kira_studio::tab_requests::{self, TabRequest, TabRequests};
use kira_studio::tree::reveal_menu;
use kira_studio::view_op::{Failed, Move, PagedState, Status};
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, action_button, alert, badge, empty_state,
};
use kira_ui::overlay::tooltip_card;
use kira_ui::timer::Interval;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::model::{SortSpec, TabRecord};
use serde_json::json;

use crate::doc_list::{self, Doc, DocList, ListState};
use crate::documents::edit::EDITOR_HEIGHT;
use crate::filter_history::{History, HistoryHost};
use crate::find::{self, Find, FindHost, find_fields};
use crate::pager::{self, PAGE_SIZES, Paged, sync_jump};
use crate::view::{self, patch_tab, say};
use crate::{committed, dirty};

pub(crate) const KIND: &str = "document";

pub(crate) struct DocumentKind;

fn state_of(page_size: i64, page_index: i64) -> Json {
    json!({
        "pageSize": page_size,
        "pageIndex": page_index,
        "search": "",
        "sort": null,
        "projection": null,
        "expanded": {},
    })
}

fn page_size_of(state: &Json, fallback: i64) -> i64 {
    state
        .get("pageSize")
        .and_then(Json::as_i64)
        .filter(|size| PAGE_SIZES.contains(size))
        .unwrap_or(fallback)
}

impl TabKind for DocumentKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        let index = stored.get("pageIndex").and_then(Json::as_i64).unwrap_or(0);
        let mut state = state_of(page_size_of(&stored, 100), index.max(0));
        let fields = state.as_object_mut()?;
        for (key, value) in stored.as_object()? {
            if fields.contains_key(key) && key != "pageSize" && key != "pageIndex" {
                fields.insert(key.clone(), value.clone());
            }
        }
        Some(state)
    }

    fn default_state(&self) -> Json {
        state_of(100, 0)
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        state_of(page_size_of(&tab.state, 100), 0)
    }

    view::node_tab_methods!();

    fn icon(&self, _tab: &TabRecord, _cx: &App) -> TabIcon {
        TabIcon::Named("json".into())
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        dirty::is_dirty(tab_id, cx)
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        vec![dirty::watch(redraw, cx)]
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        dirty::set(tab_id, false, cx);
    }

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

/// The page on screen.
pub(crate) struct Shown {
    docs: Rc<Vec<Doc>>,
    strategy: Strategy,
}

impl Shown {
    fn new(page: &DocumentPage) -> Self {
        Self {
            docs: Rc::new(doc_list::docs_of(page)),
            strategy: page.position.strategy,
        }
    }
}

pub(crate) struct DocumentView {
    window: AnyWindowHandle,
    tab_id: String,
    connection_id: String,
    path: String,
    tabs: Entity<TabsStore>,
    page_size: i64,
    page_index: i64,
    /// The find filter as last applied; empty finds everything.
    search: String,
    sort: Option<SortSpec>,
    projection: Option<Vec<String>>,
    state: PagedState,
    shown: Option<Rc<Shown>>,
    /// Every document is open unless closed.
    list: ListState,
    action_error: Option<String>,
    history: History,
    find: Find,
    fields: Option<projection::Draft>,
    creating: Option<edit::Draft>,
    editing: Option<edit::Draft>,
    /// A write is on its way.
    saving: bool,
    save_key: Option<Registration>,
    jump: Entity<InputState>,
    filters: tools::Filters,
    reconnecting: bool,
    refresh_key: Option<Registration>,
    find_key: Option<Registration>,
    /// Dropping it stops waiting for the reply.
    loading: Option<Task<()>>,
    counting: Option<Task<()>>,
    tr: Translator,
    /// Takes the focus of a click on nothing focusable, so a filter box blurs.
    root_focus: FocusHandle,
    tick: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl DocumentView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let saved = &tab.state;
        let search = saved.get("search").and_then(Json::as_str).unwrap_or("");
        let sort: Option<SortSpec> = saved
            .get("sort")
            .and_then(|s| serde_json::from_value(s.clone()).ok());
        let projection = saved
            .get("projection")
            .and_then(Json::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            });
        let mut list = ListState::new(true, cx);
        list.toggled = saved
            .get("expanded")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
            .filter(|(_, open)| open.as_bool() == Some(false))
            .map(|(id, _)| id.clone())
            .collect();
        let jump = cx.new(|cx| InputState::new(window, cx));
        let filters = tools::Filters::new(search, sort.as_ref(), window, cx);
        let connections = Connections::shared(cx);
        let mut subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            pager::watch_jump(&jump, window, cx),
            cx.observe_global_in::<TabRequests>(window, |view, window, cx| {
                view.take_requests(window, cx);
            }),
            committed::observe(
                cx,
                |view: &Self| (&view.connection_id, &view.path),
                |view, cx| {
                    if view.shown.is_some() && view.connected(cx) {
                        view.load(Move::to(view.page_index, view.page_size), cx);
                    }
                },
            ),
            SettingsStore::observe(cx),
        ];
        subscriptions.extend(filters.subscribe(window, cx));
        let find = Find::new(window, cx);
        subscriptions.push(find.subscribe(window, cx));
        if let Some(log) = Shared::<OpLog>::try_get(cx) {
            subscriptions.push(cx.observe(&log, |_, _, cx| cx.notify()));
        }
        cx.defer_in(window, |view, window, cx| view.take_requests(window, cx));
        let default = SettingsStore::get(cx).data.default_page_size;
        let mut view = Self {
            window: window.window_handle(),
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            page_size: page_size_of(saved, default),
            page_index: saved
                .get("pageIndex")
                .and_then(Json::as_i64)
                .map_or(0, |i| i.max(0)),
            search: search.to_owned(),
            sort,
            projection,
            state: PagedState::default(),
            shown: None,
            list,
            action_error: None,
            history: History::default(),
            find,
            fields: None,
            creating: None,
            editing: None,
            saving: false,
            save_key: None,
            jump,
            filters,
            reconnecting: false,
            refresh_key: None,
            find_key: None,
            loading: None,
            counting: None,
            tr: Translator::new(Clock::locale(cx).clone()),
            root_focus: cx.focus_handle(),
            tick: None,
            _subscriptions: subscriptions,
        };
        sync_jump(&view, window, cx);
        view.load_if_due(cx);
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        Connections::shared(cx).read(cx).status(&self.connection_id) == "connected"
    }

    /// The shown page no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        self.shown.is_some() && !self.connected(cx)
    }

    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let idle = self.state.status == Status::Idle;
        if idle && self.shown.is_none() && self.loading.is_none() && self.connected(cx) {
            self.load(Move::to(self.page_index, self.page_size), cx);
        }
        cx.notify();
    }

    /// The find filter the engine reads; a blank one finds everything.
    fn filter(&self) -> Option<String> {
        (!self.search.trim().is_empty()).then(|| self.search.clone())
    }

    fn load(&mut self, to: Move, cx: &mut Context<Self>) {
        let before = self.page_index;
        self.page_index = to.page_index;
        let op_id = self.state.begin();
        let read = Read {
            op_id: op_id.clone(),
            tab_id: self.tab_id.clone(),
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            projection: self.projection.clone(),
            filter: self.filter(),
            sort: self.sort.clone(),
            page_size: self.page_size,
            cursor: to.cursor,
        };
        let reply = data::read(&read, cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                view.landed(&op_id, before, reply, cx);
                view.loading = None;
            })
            .ok();
        }));
        cx.notify();
    }

    fn landed(
        &mut self,
        op_id: &str,
        before: i64,
        reply: Result<Page, EngineError>,
        cx: &mut Context<Self>,
    ) {
        let error = match reply {
            Ok(Page::Document(page)) => {
                if self.state.apply(op_id, &page.position) {
                    self.list.opened.clear();
                    self.list.selected = None;
                    self.shown = Some(Rc::new(Shown::new(&page)));
                    find::rescan(self, cx);
                    // An edited document that left the page takes its draft with it.
                    if self.editing.is_some() && self.editing_row().is_none() {
                        self.close_draft(false, cx);
                    }
                }
                None
            }
            Ok(other) => Some(EngineError {
                code: String::new(),
                message: format!("unexpected {} page", other.kind()),
                details: None,
            }),
            Err(error) => Some(error),
        };
        if let Some(error) = error
            && self.state.fail(op_id, error) != Failed::Superseded
        {
            // The page still shown is the one before.
            self.page_index = before;
        }
        let patch = json!({ "pageIndex": self.page_index, "pageSize": self.page_size });
        self.save(&patch, cx);
        cx.notify();
    }

    fn save(&self, patch: &Json, cx: &mut Context<Self>) {
        patch_tab(&self.tabs, &self.tab_id, KIND, patch, cx);
    }

    /// A state-changing control goes back to page one: the tokens of the old query are stale.
    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.reset_tokens();
        self.load(Move::to(0, self.page_size), cx);
        sync_jump(self, window, cx);
    }

    fn set_query(
        &mut self,
        search: String,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if search == self.search && sort == self.sort {
            return;
        }
        if search != self.search {
            self.state.clear_count();
        }
        self.search = search;
        self.sort = sort;
        self.save(&json!({ "search": self.search, "sort": self.sort }), cx);
        self.restart(window, cx);
    }

    fn take_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for asked in tab_requests::take(&self.tab_id, cx) {
            match asked {
                TabRequest::Count => self.count(cx),
                TabRequest::Apply { filter, sort } => {
                    self.set_query(filter.unwrap_or_default(), sort, window, cx);
                    self.revert_query(window, cx);
                }
                TabRequest::Project(_) | TabRequest::Sort(_) => {}
            }
        }
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let (stamp, refresh) = self.state.begin_count();
        let filter = self.filter();
        let reply = data::count(
            &self.tab_id,
            &self.connection_id,
            &self.path,
            filter.as_deref(),
            refresh,
            cx,
        );
        self.counting = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                view.state.apply_count(stamp, reply);
                view.counting = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Drops the cached results of this collection, then reads the page again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let at = Move::to(self.page_index, self.page_size);
        let dropped = data::invalidate(&self.connection_id, &self.path, None::<Scope>, cx);
        cx.spawn(async move |this, cx| {
            // A failed invalidation shows as the read's own error, or not at all.
            dropped.await.ok();
            this.update(cx, |view, cx| view.load(at, cx)).ok();
        })
        .detach();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.state.op_id.clone() {
            data::cancel(&op_id, cx);
        }
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        let id = self.connection_id.clone();
        view::reconnect(
            &id,
            |view| &mut view.reconnecting,
            Self::reconnected,
            self,
            cx,
        );
    }

    fn reconnected(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                self.state.status = Status::Idle;
                self.shown = None;
                self.load_if_due(cx);
            }
            Err(error) => {
                self.state.status = Status::Error;
                self.state.error = Some(EngineError {
                    code: String::new(),
                    message: error,
                    details: None,
                });
            }
        }
    }

    fn save_closed(&self, cx: &mut Context<Self>) {
        let expanded: serde_json::Map<String, Json> = self
            .list
            .toggled
            .iter()
            .map(|id| (id.clone(), Json::Bool(false)))
            .collect();
        self.save(&json!({ "expanded": expanded }), cx);
        cx.notify();
    }

    fn body_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let docs = self.shown.as_ref().map(|s| s.docs.len());
        let rows = self.drawn_rows();
        let body = match docs {
            Some(1..) if rows.is_empty() => self.no_matches(cx),
            Some(1..) => doc_list::list(self, rows, cx),
            _ => {
                let title = match docs {
                    Some(_) => say(studio::DOCUMENTS_EMPTY, cx),
                    None => say(common::STATE_LOADING_LOADING, cx),
                };
                empty_state(title)
                    .icon("json")
                    .loading(docs.is_none())
                    .fill(true)
                    .into_any_element()
            }
        };
        mark("document-list", div().size_full().child(body)).into_any_element()
    }
}

impl DocumentView {
    /// The page rows drawn: all of them, or what the search leaves.
    fn drawn_rows(&self) -> Vec<usize> {
        let count = self.shown.as_ref().map_or(0, |s| s.docs.len());
        self.find.filtered().unwrap_or_else(|| (0..count).collect())
    }

    fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.open {
            find::close(self, window, cx);
        } else {
            find::open(self, window, cx);
        }
    }

    /// The search filters every loaded document away.
    fn no_matches(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let show_all = action_button("document-show-all-rows")
            .label(say(studio::SEARCH_SHOW_ALL_ROWS_LABEL, cx))
            .variant(ButtonVariant::Dialog)
            .on_press(move |_, cx| {
                view.update(cx, find::show_all).ok();
            });
        let panel = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
            .icon("search")
            .fill(true)
            .child(show_all);
        mark("document-no-matching-rows", div().size_full().child(panel)).into_any_element()
    }
}

impl FindHost for DocumentView {
    const PREFIX: &'static str = "document-";

    find_fields!();

    fn find_rows(&self) -> Option<usize> {
        self.shown.as_ref().map(|s| s.docs.len())
    }

    // A document is searched as its one preview line.
    fn find_step(&self, scan: &mut Scan) {
        if let Some(shown) = &self.shown {
            scan.step(shown.docs.len(), 1, |row, _| {
                Some(document::preview_line(&shown.docs.get(row)?.body))
            });
        }
    }

    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        Some((row, column))
    }

    fn find_reveal(&mut self, row: usize, _column: usize, cx: &mut Context<Self>) {
        if let Some(at) = self.drawn_rows().iter().position(|&r| r == row) {
            self.list.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn find_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.list.focus.clone().focus(window, cx);
    }

    fn find_redraw(&mut self, _keep: bool, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl HistoryHost for DocumentView {
    fn history(&self) -> &History {
        &self.history
    }

    fn history_mut(&mut self) -> &mut History {
        &mut self.history
    }

    fn scope(&self) -> (String, String) {
        (self.connection_id.clone(), self.path.clone())
    }

    fn applied(&self) -> (Option<String>, Option<SortSpec>) {
        (self.filter(), self.sort.clone())
    }

    fn apply(
        &mut self,
        filter: Option<String>,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_query(filter.unwrap_or_default(), sort, window, cx);
        self.revert_query(window, cx);
    }

    fn history_failed(&mut self, error: String) {
        self.action_error = Some(error);
    }
}

impl DocList for DocumentView {
    const ROW: &'static str = "document-row";

    fn docs(&self) -> Option<Rc<Vec<Doc>>> {
        self.shown.as_ref().map(|s| s.docs.clone())
    }

    fn list_state(&self) -> Option<&ListState> {
        Some(&self.list)
    }

    fn list_state_mut(&mut self) -> Option<&mut ListState> {
        Some(&mut self.list)
    }

    fn open_changed(&mut self, cx: &mut Context<Self>) {
        self.save_closed(cx);
    }

    fn search_match(&self, row: usize) -> Option<bool> {
        self.find.matched(row)
    }

    fn search_preview(&self) -> Option<Rc<RefCell<Scan>>> {
        self.find.scan.clone()
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.list.selected = Some(row);
        let items = self.row_menu(row, cx);
        open_menu(window, at, items, cx);
        cx.notify();
    }

    fn row_extras(&mut self, row: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let badge = self.editing_row().filter(|&at| at == row).map(|_| {
            badge("document-editing-badge")
                .label(say(studio::DOCUMENTS_EDITING_STATUS, cx))
                .variant(BadgeVariant::Warn)
                .into_any_element()
        });
        badge.into_iter().chain(self.row_actions(row, cx)).collect()
    }

    fn editing(&self) -> Option<(usize, f32)> {
        self.editing_row().map(|row| (row, EDITOR_HEIGHT))
    }

    fn row_editor(&mut self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.editing_row() == Some(row)).then(|| self.editor_panel(false, cx))
    }
}

impl DocumentView {
    /// Edit and delete, at the end of a head line.
    fn row_actions(&mut self, row: usize, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let gates = self.gates(cx);
        let edit_off = self.edit_off(&gates, row, cx);
        let view = cx.entity();
        let press = |f: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| f(view, row, window, cx));
            }
        };
        let button = |id: &'static str,
                      icon: &'static str,
                      off: Option<SharedString>,
                      label: SharedString| {
            action_button(id)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::default())
                .disabled(off.is_some())
                .tooltip(tooltip_card(off.unwrap_or(label)))
        };
        let edit = button(
            "document-edit",
            "edit",
            edit_off,
            say(common::ACTION_EDIT_LABEL, cx),
        )
        .on_press(press(Self::start_edit));
        let delete = button(
            "document-delete",
            "trash",
            gates.delete,
            say(common::ACTION_DELETE_LABEL, cx),
        )
        .on_press(press(Self::delete));
        [
            mark("document-edit-wrap", div().flex_none().child(edit)).into_any_element(),
            mark("document-delete-wrap", div().flex_none().child(delete)).into_any_element(),
        ]
    }
}

impl Paged for DocumentView {
    fn paged(&self) -> &PagedState {
        &self.state
    }

    fn position(&self) -> (i64, i64) {
        (self.page_index, self.page_size)
    }

    fn jump_input(&self) -> &Entity<InputState> {
        &self.jump
    }

    fn on_screen(&self, cx: &App) -> bool {
        self.tabs
            .read(cx)
            .tab(&self.tab_id)
            .is_some_and(|t| t.active)
    }

    fn go(&mut self, to: Option<Move>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = to {
            self.load(to, cx);
            sync_jump(self, window, cx);
        }
    }

    fn set_page_size(&mut self, size: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.page_size = size;
        self.save(&json!({ "pageSize": size, "pageIndex": 0 }), cx);
        self.restart(window, cx);
    }
}

impl Render for DocumentView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.find_key = Some(view::command(ShortcutId::ViewFind, find::open, window, cx));
        self.refresh_key = Some(view::command(
            ShortcutId::ViewRefresh,
            |view: &mut Self, _, cx| view.refresh(cx),
            window,
            cx,
        ));
        // Saving has a key only while there is a draft; the new one is saved first.
        let draft = self.creating.is_some() || self.editing.is_some();
        self.save_key = draft.then(|| {
            view::command(
                ShortcutId::FormSave,
                |view: &mut Self, window, cx| {
                    let new = view.creating.is_some();
                    view.save_draft(new, window, cx);
                },
                window,
                cx,
            )
        });
        let mut root = div()
            .key_context("KiraView")
            .track_focus(&self.root_focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(self.head(cx))
            .child(self.toolbar(cx))
            .child(self.filter_bar(cx))
            .children(find::bar(self, cx));
        let stale = self.stale(cx);
        if stale {
            root = root.child(view::stale_strip(
                "document-stale",
                "document-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        for (testid, message) in [
            (
                "document-error",
                self.state.error.as_ref().map(|e| e.message.clone()),
            ),
            ("document-action-error", self.action_error.clone()),
        ] {
            if let Some(message) = message {
                let strip = alert(AlertVariant::Error).strip(true).child(text(message));
                root = root.child(mark(testid, strip));
            }
        }
        let body = if !self.connected(cx) && self.shown.is_none() {
            let panel = view::disconnected_panel(
                "document-reconnect-load",
                self.reconnecting,
                Self::reconnect,
                cx,
            );
            mark("document-reconnect", div().size_full().child(panel)).into_any_element()
        } else {
            self.body_list(cx)
        };
        let root = root
            .children(self.new_panel(cx))
            .child(div().flex_1().min_h_0().child(body));
        mark("document-view", root.children(self.fields_menu(cx))).data("path", self.path.clone())
    }
}
