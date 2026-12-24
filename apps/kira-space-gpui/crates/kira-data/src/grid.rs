//! The grid data view: the `data` tab of a table or view.

mod cell;
mod columns;
mod committed;
mod dirty;
mod edit;
mod fk;
mod history;
mod menu;
mod preview;
pub(crate) mod privacy;
mod search;
pub(crate) mod source;
mod sql;
mod suggest;
mod tips;
mod tools;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{App, Context, Entity, SharedString, Subscription, Task, Window, div};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::layout::LayoutStore;
use kira_core::oplog::OpLog;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId};
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{Redraw, TabIcon, TabKind};
use kira_grid::{GridEvent, GridView, RowSource};
use kira_i18n::Translator;
use kira_i18n::messages::catalog::studio;
use kira_query::{client, hub};
use kira_studio::data::{self, Read, Scope};
use kira_studio::engine::EngineError;
use kira_studio::page::{Page, TabularPage};
use kira_studio::pending::{Pending, RowIndex};
use kira_studio::view_op::{Failed, Move, PagedState, Status, text_sort_terms};
use kira_studio::{Connections, path};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::timer::Interval;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::bridge::{TREE_SERVICE_DESCRIBE, TreeDescribeArgs};
use kira_wire::channels::MASK_RULES_CHANGED;
use kira_wire::model::{ObjectMeta, SortSpec, SortTerm, TabRecord};
use serde_json::json;

use crate::celleditor::{self, CellPanel};
use crate::find::{self, Find};
use crate::view::say;
use crate::view::{self, patch_tab};
use kira_core::dialogs::context_menu::MenuItem;
use kira_studio::tab_requests::{self, TabRequest, TabRequests};
use kira_studio::tree::reveal_menu;
use source::{Empty, Meta, PageSource, column_order};

pub(crate) const KIND: &str = "data";

const PAGE_SIZES: [i64; 4] = [10, 100, 1000, 10_000];

pub(crate) struct DataKind;

fn state_of(page_size: i64, page_index: i64) -> Json {
    json!({
        "pageSize": page_size,
        "pageIndex": page_index,
        "filter": null,
        "sort": null,
        "projection": null,
        "columnWidths": {},
        "columnOrder": null,
        "scrollTop": 0,
        "scrollLeft": 0,
    })
}

fn page_size_of(state: &Json, fallback: i64) -> i64 {
    state
        .get("pageSize")
        .and_then(Json::as_i64)
        .filter(|size| PAGE_SIZES.contains(size))
        .unwrap_or(fallback)
}

fn page_index_of(state: &Json) -> i64 {
    state
        .get("pageIndex")
        .and_then(Json::as_i64)
        .map_or(0, |index| index.max(0))
}

impl TabKind for DataKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        let mut state = state_of(page_size_of(&stored, 100), page_index_of(&stored));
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

    /// A copy starts from the first page, unfiltered.
    fn duplicate(&self, tab: &TabRecord) -> Json {
        state_of(page_size_of(&tab.state, 100), 0)
    }

    fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
        reveal_menu(tab, cx)
    }

    fn title(&self, tab: &TabRecord, _cx: &App) -> SharedString {
        path::tail(&tab.path)
            .map_or_else(|| tab.path.clone(), |(_, name)| name)
            .into()
    }

    fn icon(&self, tab: &TabRecord, _cx: &App) -> TabIcon {
        TabIcon::Named(match path::tail(&tab.path) {
            Some(("view", _)) => "eye".into(),
            Some(("matview", _)) => "symbol-structure".into(),
            _ => "table".into(),
        })
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        let all = Shared::<Connections>::try_get(cx)?;
        let id = tab.connection_id.as_deref()?;
        let colour = all.read(cx).record(id)?.color.clone();
        (colour != "none").then(|| colour.into())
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

/// What a finished load tells whoever asked for it: whether the page arrived.
type Then = Box<dyn FnOnce(&mut DataView, bool, &mut Context<DataView>)>;

fn widths_of(state: &Json) -> HashMap<SharedString, f64> {
    let saved = state.get("columnWidths").and_then(Json::as_object);
    saved
        .into_iter()
        .flatten()
        .filter_map(|(column, width)| Some((column.clone().into(), width.as_f64()?)))
        .collect()
}

pub(crate) struct DataView {
    tab_id: String,
    connection_id: String,
    path: String,
    tabs: Entity<TabsStore>,
    page_size: i64,
    page_index: i64,
    filter: Option<String>,
    sort: Option<SortSpec>,
    projection: Option<Vec<String>>,
    column_order: Vec<String>,
    state: PagedState,
    rows: Option<Rc<RowIndex>>,
    meta: Option<ObjectMeta>,
    pending: Pending,
    /// The page rows the grid shows when a search filters them.
    shown: Option<Rc<Vec<usize>>>,
    find: Find,
    privacy: privacy::Privacy,
    history: history::History,
    columns: Option<columns::Draft>,
    edit: edit::EditState,
    grid: Entity<GridView>,
    cell_panel: Entity<CellPanel>,
    layout: Entity<LayoutStore>,
    jump: Entity<InputState>,
    filters: tools::Filters,
    reconnecting: bool,
    refresh_key: Option<Registration>,
    find_key: Option<Registration>,
    columns_key: Option<Registration>,
    fk_preview: Option<fk::Preview>,
    /// Dropping it stops waiting for the reply.
    loading: Option<Task<()>>,
    /// Waiting for a page: a newer load takes these over from the one it supersedes.
    after_load: Vec<Then>,
    tr: Translator,
    /// Redraws the elapsed time while an op of this tab runs.
    tick: Option<Interval>,
    counting: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn names(state: &Json, key: &str) -> Option<Vec<String>> {
    let list = state.get(key)?.as_array()?;
    Some(
        list.iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    )
}

impl DataView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let jump = cx.new(|cx| InputState::new(window, cx));
        let grid = cx.new(|_| GridView::new(Rc::new(Empty)));
        let cell_panel = cx.new(|cx| CellPanel::new(tab.id.clone(), false, window, cx));
        let widths = widths_of(&tab.state);
        grid.update(cx, |grid, _| grid.restore_widths(widths));
        let filter = tab
            .state
            .get("filter")
            .and_then(Json::as_str)
            .map(str::to_owned);
        let sort = tab
            .state
            .get("sort")
            .and_then(|s| serde_json::from_value(s.clone()).ok());
        let filters = tools::Filters::new(filter.as_deref(), sort.as_ref(), window, cx);
        let connections = Connections::shared(cx);
        let mut subscriptions = vec![
            cx.observe_in(&connections, window, |view, _, window, cx| {
                // An edit still being typed is staged: the lost page takes no more input.
                if view.stale(cx) {
                    view.end_edit(true, window, cx);
                }
                view.load_if_due(cx);
            }),
            cx.observe_self(|view, cx| {
                dirty::set(&view.tab_id, !view.pending.is_empty(), cx);
            }),
            cx.subscribe_in(&cell_panel, window, |view, _, event, window, cx| {
                view.on_panel(event, window, cx);
            }),
            // The panel reads the selection when this view draws.
            cx.observe(&layout, |_, _, cx| cx.notify()),
            cx.subscribe_in(&grid, window, |view, _, event, window, cx| {
                view.on_grid(*event, window, cx);
            }),
            cx.subscribe_in(&jump, window, |view, input, event, window, cx| {
                let typed = input.read(cx).value().trim().parse::<i64>().ok();
                let apply = match event {
                    InputEvent::PressEnter { .. } => true,
                    // Leaving a changed field applies it; a tab switch does not.
                    InputEvent::Blur => typed != Some(view.page_index + 1) && view.on_screen(cx),
                    _ => false,
                };
                if apply {
                    view.jump_to(typed, window, cx);
                }
            }),
        ];
        let rules = cx.entity().downgrade();
        subscriptions.push(hub::subscribe(MASK_RULES_CHANGED, cx, move |push, cx| {
            if let Ok(event) = push.payload {
                rules
                    .update(cx, |view, cx| view.rules_changed(event, cx))
                    .ok();
            }
        }));
        subscriptions.push(
            cx.observe_global_in::<TabRequests>(window, |view, window, cx| {
                view.take_requests(window, cx);
            }),
        );
        cx.defer_in(window, |view, window, cx| view.take_requests(window, cx));
        subscriptions.push(committed::observe(cx));
        subscriptions.extend(filters.subscribe(window, cx));
        subscriptions.push(SettingsStore::observe(cx));
        if let Some(log) = Shared::<OpLog>::try_get(cx) {
            subscriptions.push(cx.observe(&log, |_, _, cx| cx.notify()));
        }
        let find = Find::new(window, cx);
        subscriptions.push(find.subscribe(window, cx));
        let default = SettingsStore::get(cx).data.default_page_size;
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            page_size: page_size_of(&tab.state, default),
            page_index: page_index_of(&tab.state),
            filter,
            sort,
            projection: names(&tab.state, "projection"),
            column_order: names(&tab.state, "columnOrder").unwrap_or_default(),
            state: PagedState::default(),
            rows: None,
            meta: None,
            pending: Pending::default(),
            shown: None,
            find,
            privacy: privacy::Privacy::default(),
            history: history::History::default(),
            columns: None,
            edit: edit::EditState::default(),
            grid,
            cell_panel,
            layout,
            jump,
            filters,
            reconnecting: false,
            refresh_key: None,
            find_key: None,
            columns_key: None,
            fk_preview: None,
            loading: None,
            after_load: Vec::new(),
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
            counting: None,
            _subscriptions: subscriptions,
        };
        view.sync_jump(window, cx);
        view.load_if_due(cx);
        view.load_rules(cx, |_, _| {});
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        Connections::shared(cx).read(cx).status(&self.connection_id) == "connected"
    }

    /// The shown page no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        self.rows.is_some() && !self.connected(cx)
    }

    /// The first load of a tab whose connection is up.
    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let idle = self.state.status == Status::Idle;
        if idle && self.rows.is_none() && self.loading.is_none() && self.connected(cx) {
            self.load(Move::to(self.page_index, self.page_size), cx);
        }
        cx.notify();
    }

    fn load(&mut self, to: Move, cx: &mut Context<Self>) {
        self.load_then(to, None, cx);
    }

    fn load_then(&mut self, to: Move, then: Option<Then>, cx: &mut Context<Self>) {
        let before = self.page_index;
        self.page_index = to.page_index;
        let op_id = self.state.begin();
        let read = Read {
            op_id: op_id.clone(),
            tab_id: self.tab_id.clone(),
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            projection: self.projection.clone(),
            filter: self.filter.clone(),
            sort: self.sort.clone(),
            page_size: self.page_size,
            cursor: to.cursor,
        };
        let reply = data::read(&read, cx);
        self.after_load.extend(then);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                let landed = view.landed(&op_id, before, reply, cx);
                view.loading = None;
                for then in std::mem::take(&mut view.after_load) {
                    then(view, landed, cx);
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// Whether the page arrived and shows.
    fn landed(
        &mut self,
        op_id: &str,
        before: i64,
        reply: Result<Page, EngineError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut shown = false;
        let error = match reply {
            Ok(Page::Tabular(page)) => {
                if self.state.apply(op_id, &page.position) {
                    self.show(page, cx);
                    shown = true;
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
        self.save_position(cx);
        cx.notify();
        shown
    }

    fn show(&mut self, page: TabularPage, cx: &mut Context<Self>) {
        self.drop_editor(cx);
        let key = self.meta.as_ref().map(|m| m.primary_key.as_slice());
        self.rows = Some(Rc::new(RowIndex::new(Rc::new(page), key)));
        // Another page's records: nothing to carry the selection over to.
        self.shown = None;
        find::rescan(self, cx);
        self.redraw(false, cx);
        if self.meta.is_none() {
            self.describe(cx);
        }
    }

    /// Rebuilds the grid's rows; `keep` holds scroll and selection over the same page.
    fn redraw(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        let order = column_order(rows.page(), &self.column_order);
        let foreign = self.meta.as_ref().map_or_else(Vec::new, |meta| {
            let keys = meta.foreign_keys.iter().flat_map(|k| k.columns.clone());
            keys.collect()
        });
        let referenced = self
            .meta
            .as_ref()
            .filter(|meta| !meta.referenced_by.is_empty())
            .map_or_else(Vec::new, |meta| meta.primary_key.clone());
        let next = self.find.filtered().map(Rc::new);
        // A changed filter moves records; the selection and an open editor follow them.
        let moved = next != self.shown;
        let selected = moved.then(|| {
            let selection = self.grid.read(cx).selection();
            selection.map_rows(|at| Some(self.data_row(at) as u64))
        });
        self.shown = next;
        let meta = Meta {
            tips: self.column_tips(cx),
            unsorted: false,
            sort: shown_sort(self.sort.as_ref(), rows.page()),
            foreign,
            referenced,
            badges: (
                say(studio::DEFINITION_PRIMARY_KEY_LABEL, cx),
                say(studio::DEFINITION_FOREIGN_KEY_LABEL, cx),
            ),
            masks: self.privacy.masks.clone(),
            shown: self.shown.clone(),
            first_row: u64::try_from(self.page_index * self.page_size).unwrap_or(0),
            scan: self.find.scan.clone(),
            current: find::current_match(self),
        };
        let empty = say(studio::COMMON_NO_ROWS_EMPTY, cx);
        let source: Rc<dyn RowSource> = Rc::new(PageSource::new(
            rows,
            order,
            self.pending.clone(),
            meta,
            empty,
        ));
        self.grid.update(cx, |grid, cx| {
            if keep {
                grid.replace_source(source, cx);
            } else {
                grid.set_source(source, cx);
            }
        });
        if let Some(selected) = selected {
            let selected = selected.map_rows(|row| {
                let row = usize::try_from(row).ok()?;
                self.display_row(row).map(|at| at as u64)
            });
            self.grid.update(cx, |grid, cx| grid.select(selected, cx));
        }
        if moved {
            self.follow_editor(cx);
        }
        cx.notify();
    }

    /// The page row, or insert past the page, at display row `at`.
    fn data_row(&self, at: u64) -> usize {
        let at = usize::try_from(at).unwrap_or(usize::MAX);
        match &self.shown {
            Some(shown) => shown
                .get(at)
                .copied()
                .unwrap_or_else(|| self.page_rows() + at.saturating_sub(shown.len())),
            None => at,
        }
    }

    /// Where page row or insert `row` is drawn.
    fn display_row(&self, row: usize) -> Option<usize> {
        match &self.shown {
            Some(shown) if row < self.page_rows() => shown.iter().position(|&r| r == row),
            Some(shown) => Some(shown.len() + row - self.page_rows()),
            None => Some(row),
        }
    }

    /// Keys for the grid: a failure leaves the badges and jump buttons out, rows still show.
    fn describe(&mut self, cx: &mut Context<Self>) {
        let args = TreeDescribeArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            tab_id: Some(self.tab_id.clone()),
            ..TreeDescribeArgs::default()
        };
        let call = client::call(TREE_SERVICE_DESCRIBE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let Ok(result) = call.wait().await else {
                return;
            };
            this.update(cx, |view, cx| {
                view.meta = Some(result.meta);
                if let Some(rows) = view.rows.take() {
                    let key = view.meta.as_ref().map(|m| m.primary_key.as_slice());
                    view.rows = Some(Rc::new(RowIndex::new(rows.page().clone(), key)));
                }
                view.redraw(true, cx);
            })
            .ok();
        })
        .detach();
    }

    fn take_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for asked in tab_requests::take(&self.tab_id, cx) {
            match asked {
                TabRequest::Count => self.count(cx),
                TabRequest::Apply { filter, sort } => {
                    self.set_query(filter, sort, window, cx);
                    self.revert_query(window, cx);
                }
                TabRequest::Project(column) => {
                    let mut names = self.projection.clone().unwrap_or_default();
                    if self.projection.is_some() && !names.contains(&column) {
                        names.push(column);
                        self.set_projection(Some(names), window, cx);
                    }
                }
                TabRequest::Sort(column) => {
                    let sort = SortSpec {
                        kind: "structured".to_owned(),
                        terms: vec![SortTerm {
                            column,
                            direction: "asc".to_owned(),
                        }],
                        ..SortSpec::default()
                    };
                    self.set_query(self.filter.clone(), Some(sort), window, cx);
                    self.revert_query(window, cx);
                }
            }
        }
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let (stamp, refresh) = self.state.begin_count();
        let reply = data::count(
            &self.tab_id,
            &self.connection_id,
            &self.path,
            self.filter.as_deref(),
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

    fn save_position(&self, cx: &mut Context<Self>) {
        let patch = json!({ "pageIndex": self.page_index, "pageSize": self.page_size });
        self.save(patch, cx);
    }

    fn save(&self, patch: Json, cx: &mut Context<Self>) {
        patch_tab(&self.tabs, &self.tab_id, KIND, &patch, cx);
    }

    fn save_widths(&mut self, cx: &mut Context<Self>) {
        let widths = self.grid.read(cx).widths_set();
        let widths: serde_json::Map<String, Json> = widths
            .iter()
            .map(|(column, width)| (column.to_string(), json!(width)))
            .collect();
        self.save(json!({ "columnWidths": widths }), cx);
    }

    /// A state-changing control goes back to page one: the tokens of the old query are stale.
    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.reset_tokens();
        self.load(Move::to(0, self.page_size), cx);
        self.sync_jump(window, cx);
    }

    fn set_query(
        &mut self,
        filter: Option<String>,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if filter != self.filter {
            self.state.clear_count();
        }
        self.filter = filter;
        self.sort = sort;
        self.save(json!({ "filter": self.filter, "sort": self.sort }), cx);
        self.restart(window, cx);
    }

    fn set_projection(
        &mut self,
        projection: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.projection = projection;
        self.save(json!({ "projection": self.projection }), cx);
        self.restart(window, cx);
    }

    fn set_page_size(&mut self, size: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.page_size = size;
        // Saved on the choice: a window closing before the page arrives keeps it.
        self.save(json!({ "pageSize": size, "pageIndex": 0 }), cx);
        self.restart(window, cx);
    }

    fn go(&mut self, to: Option<Move>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = to {
            self.load(to, cx);
            self.sync_jump(window, cx);
        }
    }

    /// A rejected entry restores the current page number; a jump stops at the last known page.
    fn jump_to(&mut self, typed: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typed) = typed.filter(|page| *page >= 1) else {
            self.sync_jump(window, cx);
            return;
        };
        let last = self.state.last(self.page_size).map(|m| m.page_index);
        let index = last.map_or(typed - 1, |last| last.min(typed - 1));
        self.go(Some(Move::to(index, self.page_size)), window, cx);
    }

    fn sync_jump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = (self.page_index + 1).to_string();
        self.jump
            .update(cx, |input, cx| input.set_value(page, window, cx));
    }

    /// Drops the cached results of this object, then reads the page again.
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
        self.reconnecting = true;
        view::connect(&self.connection_id, cx, |view: &mut Self, result, cx| {
            view.reconnecting = false;
            match result {
                Ok(()) => {
                    view.state.status = Status::Idle;
                    view.rows = None;
                    view.load_if_due(cx);
                }
                Err(error) => {
                    view.state.status = Status::Error;
                    view.state.error = Some(EngineError {
                        code: String::new(),
                        message: error,
                        details: None,
                    });
                }
            }
        });
    }

    fn on_grid(&mut self, event: GridEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            GridEvent::Activate { row, column } => self.begin_edit(row, column, window, cx),
            GridEvent::Menu { row, column, at } => self.cell_menu(row, column, at, window, cx),
            GridEvent::HeaderMenu { column, at } => self.header_menu(column, at, window, cx),
            GridEvent::Sort { column, additive } => self.cycle_sort(column, additive, window, cx),
            GridEvent::Reorder { from, to } => self.reorder(from, to, cx),
            GridEvent::Resized => self.save_widths(cx),
            GridEvent::Clear => self.clear_selection(cx),
            GridEvent::DeleteRows => {
                let rows = self.selected_rows(cx);
                self.delete_rows(&rows, cx);
            }
            GridEvent::DuplicateRows => {
                if self.writable(cx) {
                    let rows = self.selected_rows(cx);
                    self.duplicate_rows(&rows, cx);
                }
            }
            GridEvent::Paste => self.paste(cx),
            GridEvent::Copied => self.announce_selection(cx),
            GridEvent::Nav { row, column, at } => {
                let row = self.data_row(row);
                self.follow(row, column, at, window, cx);
            }
            GridEvent::Selection { .. } | GridEvent::NearEnd => cx.notify(),
        }
    }

    fn disconnected(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let load = action_button("reconnect-load")
            .label(say(studio::COMMON_RECONNECT_AND_LOAD_LABEL, cx))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::default())
            .pending(self.reconnecting)
            .on_press(move |_, cx| view.update(cx, |view, cx| view.reconnect(cx)));
        let panel = empty_state(say(studio::COMMON_DISCONNECTED_EMPTY, cx))
            .icon("plug")
            .child(load);
        mark("reconnect-panel", div().size_full().child(panel))
    }
}

impl Render for DataView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the drawn tab renders, so it is the one that holds the key.
        let view = cx.entity().downgrade();
        let find = cx.entity().downgrade();
        self.find_key = Some(Commands::register(
            window,
            ShortcutId::ViewFind,
            move |window, cx| {
                find.update(cx, |view, cx| find::open(view, window, cx))
                    .ok();
            },
            cx,
        ));
        let columns = cx.entity().downgrade();
        self.columns_key = Some(Commands::register(
            window,
            ShortcutId::DataFilterColumns,
            move |window, cx| {
                let at = window.mouse_position();
                columns
                    .update(cx, |view, cx| view.open_columns(at, window, cx))
                    .ok();
            },
            cx,
        ));
        self.refresh_key = Some(Commands::register(
            window,
            ShortcutId::ViewRefresh,
            move |_, cx| {
                view.update(cx, |view, cx| view.refresh(cx)).ok();
            },
            cx,
        ));
        let mut root = div()
            .id("data-view")
            .key_context(KeyScope::View.key_context().unwrap_or_default())
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .on_key_down(cx.listener(Self::view_key))
            .child(self.head(cx))
            .child(self.toolbar(cx))
            .child(self.filter_bar(cx))
            .children(find::bar(self, cx));
        if !self.connected(cx) && self.rows.is_none() {
            return root.child(self.disconnected(cx));
        }
        if self.stale(cx) {
            root = root.child(view::stale_strip(
                "grid-stale",
                "grid-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        if self.privacy.on() {
            let why = say(studio::GRID_MASK_PREVIEW_DESCRIPTION, cx);
            let strip = alert(AlertVariant::Info).strip(true).child(text(why));
            root = root.child(mark("mask-preview-strip", strip));
        }
        if let Some(error) = &self.state.error {
            let strip = alert(AlertVariant::Error)
                .strip(true)
                .child(text(error.message.clone()));
            root = root.child(mark("error-strip", strip));
        }
        if let Some(error) = &self.edit.error {
            let strip = alert(AlertVariant::Error)
                .strip(true)
                .child(text(error.clone()));
            root = root.child(mark("data-action-error", strip));
        }
        // The described table allows editing, so a requested edit waits for it.
        if self.meta.is_some() && self.rows.is_some() && fk::EditRequests::take(&self.tab_id, cx) {
            cx.defer_in(window, |view, _, cx| view.select_first_value(cx));
        }
        let coloured = SettingsStore::get(cx).appearance.row_coloring;
        self.grid
            .update(cx, |grid, cx| grid.set_coloured(coloured, cx));
        let grid = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.grid.clone())
            .children(self.no_matches(cx));
        let grid = mark("data-grid", grid).into_any_element();
        let selected = self.selected_cell(cx);
        self.cell_panel
            .update(cx, |panel, cx| panel.show(selected, window, cx));
        root.child(celleditor::dock(grid, &self.cell_panel, &self.layout, cx))
            .children(self.fk_preview_popover(cx))
    }
}

/// The sort the headers show: typed text as far as it names columns of the page.
fn shown_sort(sort: Option<&SortSpec>, page: &TabularPage) -> Option<SortSpec> {
    let sort = sort?;
    match &sort.text {
        Some(text) => {
            let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
            tools::sort_by(text_sort_terms(text, &names))
        }
        None => Some(sort.clone()),
    }
}
