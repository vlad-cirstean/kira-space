//! The grid data view: the `data` tab of a table or view.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::settings::SettingsStore;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{TabIcon, TabKind};
use kira_grid::{Cell, ColumnKind, GridColumn, GridView, RowSource};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::data::{self, Read};
use kira_studio::engine::EngineError;
use kira_studio::page::{Page, TabularPage, TypeClass};
use kira_studio::view_op::{Failed, Move, PagedState, Status};
use kira_studio::{gate, path};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, badge, empty_state,
};
use kira_ui::forms::form_input;
use kira_ui::tokens::{colours, lengths};
use kira_ui::{KiraStyle as _, TextSize, mark, text};
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

use crate::view::{counted, say};

pub(crate) const KIND: &str = "data";

const PAGE_SIZES: [i64; 4] = [10, 100, 1000, 10_000];

/// A drawn cell reads no more of a value than this.
const CELL_BYTES: usize = 8 * 1024;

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

    fn drop_resources(&self, _tab_id: &str, _cx: &mut App) {}

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

/// The rows of one page as the grid reads them.
struct PageSource {
    page: Rc<TabularPage>,
    columns: Vec<GridColumn>,
}

impl PageSource {
    fn new(page: Rc<TabularPage>) -> Self {
        let columns = page
            .columns
            .iter()
            .map(|column| GridColumn {
                key: column.name.clone().into(),
                title: column.name.clone().into(),
                type_name: column.data_type.clone().into(),
            })
            .collect();
        Self { page, columns }
    }
}

impl RowSource for PageSource {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }

    fn row_count(&self) -> u64 {
        self.page.row_count as u64
    }

    fn cell(&self, row: u64, column: usize) -> Cell {
        let (Ok(row), Some(chunk)) = (usize::try_from(row), self.page.chunks.get(column)) else {
            return Cell::default();
        };
        if chunk.is_null(row) {
            return Cell {
                null: true,
                ..Cell::default()
            };
        }
        Cell {
            text: chunk.prefix(row, CELL_BYTES).into_owned().into(),
            truncated: chunk.is_truncated(row),
            ..Cell::default()
        }
    }

    /// The whole value: a drawn cell holds only a prefix.
    fn copy_text(&self, row: u64, column: usize) -> Option<String> {
        let row = usize::try_from(row).ok()?;
        let chunk = self.page.chunks.get(column)?;
        (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
    }

    fn kind(&self, column: usize) -> ColumnKind {
        match self.page.columns.get(column).map(|c| c.type_class) {
            Some(TypeClass::Number) => ColumnKind::Number,
            Some(TypeClass::Boolean) => ColumnKind::Boolean,
            Some(TypeClass::Temporal) => ColumnKind::Temporal,
            _ => ColumnKind::Text,
        }
    }
}

struct Empty;

impl RowSource for Empty {
    fn columns(&self) -> &[GridColumn] {
        &[]
    }

    fn row_count(&self) -> u64 {
        0
    }

    fn cell(&self, _: u64, _: usize) -> Cell {
        Cell::default()
    }
}

pub(crate) struct DataView {
    tab_id: String,
    connection_id: String,
    path: String,
    tabs: Entity<TabsStore>,
    page_size: i64,
    page_index: i64,
    state: PagedState,
    page: Option<Rc<TabularPage>>,
    grid: Entity<GridView>,
    jump: Entity<InputState>,
    reconnecting: bool,
    /// Dropping it stops waiting for the reply.
    loading: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl DataView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connections = gate::connections(cx);
        let jump = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            cx.subscribe_in(&jump, window, |view, input, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let typed = input.read(cx).value().trim().parse::<i64>().ok();
                    view.jump_to(typed, window, cx);
                }
            }),
        ];
        let default = SettingsStore::get(cx).data.default_page_size;
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            page_size: page_size_of(&tab.state, default),
            page_index: page_index_of(&tab.state),
            state: PagedState::default(),
            page: None,
            grid: cx.new(|_| GridView::new(Rc::new(Empty))),
            jump,
            reconnecting: false,
            loading: None,
            _subscriptions: subscriptions,
        };
        view.sync_jump(window, cx);
        view.load_if_due(cx);
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        gate::connections(cx).read(cx).status(&self.connection_id) == "connected"
    }

    /// The first load of a tab whose connection is up.
    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        let idle = self.state.status == Status::Idle;
        if idle && self.page.is_none() && self.connected(cx) {
            let at = Move::to(self.page_index, self.page_size);
            self.load(at, cx);
        }
        cx.notify();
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
            projection: None,
            filter: None,
            sort: None,
            page_size: self.page_size,
            cursor: to.cursor,
        };
        let reply = data::read(&read, cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| view.landed(&op_id, before, reply, cx))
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
            Ok(Page::Tabular(page)) => {
                if self.state.apply(op_id, &page.position) {
                    self.show(page, cx);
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
    }

    fn show(&mut self, page: TabularPage, cx: &mut Context<Self>) {
        let page = Rc::new(page);
        self.page = Some(page.clone());
        self.grid.update(cx, |grid, cx| {
            grid.set_source(Rc::new(PageSource::new(page)), cx);
        });
    }

    fn save_position(&self, cx: &mut Context<Self>) {
        let patch = json!({ "pageIndex": self.page_index, "pageSize": self.page_size });
        self.tabs.update(cx, |tabs, cx| {
            tabs.patch_tab_state(&self.tab_id, KIND, &patch, true, cx);
        });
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
        let dropped = data::invalidate(&self.connection_id, &self.path, None, cx);
        cx.spawn(async move |this, cx| {
            // A failed invalidation shows as the read's own error, or not at all.
            dropped.await.ok();
            this.update(cx, |view, cx| view.load(at, cx)).ok();
        })
        .detach();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(op_id) = self.state.op_id.clone() else {
            return;
        };
        kira_studio::data::cancel(&op_id, cx);
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        self.reconnecting = true;
        let done = gate::reconnect(&self.connection_id, cx);
        cx.spawn(async move |this, cx| {
            let result = done.await;
            this.update(cx, |view, cx| {
                view.reconnecting = false;
                match result {
                    Ok(()) => {
                        view.state.status = Status::Idle;
                        view.load_if_due(cx);
                    }
                    Err(error) => {
                        view.state.status = Status::Error;
                        view.state.error = Some(EngineError {
                            code: String::new(),
                            message: error.to_string(),
                            details: None,
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn head(&self, cx: &App) -> impl IntoElement {
        let tail = path::tail(&self.path);
        let title = tail
            .as_ref()
            .map_or_else(|| self.path.clone(), |(_, name)| name.clone());
        let mut head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_4))
            .h(px(lengths::BAR_H))
            .px(px(lengths::S_5))
            .bg(colours::BG_CHROME.hsla())
            .border_b_1()
            .border_color(colours::BORDER)
            .child(mark("grid-target", text(title)).heading(1));
        if let Some((kind, _)) = tail {
            head = head.child(badge("grid-kind-badge").label(kind.to_owned()));
        }
        if let Some(page) = &self.page {
            let columns = page.columns.len() as i64;
            let label = counted(studio::GRID_COLUMN_COUNT_STATUS, columns, cx);
            head = head.child(badge("grid-column-count-badge").label(label));
        }
        if let Some(count) = self.state.count {
            let label = counted(studio::GRID_ROW_COUNT_STATUS, count.value as i64, cx);
            head = head.child(badge("grid-row-count-badge").label(label));
        }
        mark("view-head", head)
    }

    fn button(
        &self,
        testid: &'static str,
        icon: &'static str,
        label: SharedString,
        enabled: bool,
        cx: &mut Context<Self>,
        press: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> impl IntoElement {
        let view = cx.entity();
        action_button(testid)
            .icon(icon)
            .tooltip(kira_ui::overlay::tooltip_card(label))
            .variant(ButtonVariant::Toolbar)
            .disabled(!enabled)
            .on_press(move |window, cx| view.update(cx, |view, cx| press(view, window, cx)))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.state.op_id.is_some();
        let has_more = self.state.has_more && !running;
        let back = self.page_index > 0 && !running;
        let last = self.state.last(self.page_size);
        let total = last
            .as_ref()
            .map_or_else(|| "?".to_owned(), |m| (m.page_index + 1).to_string());
        let pager = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .child(self.button(
                "pager-first",
                "chevron-left",
                say(studio::PAGER_FIRST_PAGE_LABEL, cx),
                back,
                cx,
                |view, window, cx| {
                    view.go(Some(Move::to(0, view.page_size)), window, cx);
                },
            ))
            .child(self.button(
                "pager-prev",
                "arrow-left",
                say(common::ACTION_PREVIOUS_PAGE_LABEL, cx),
                back,
                cx,
                |view, window, cx| {
                    let to = view.state.previous(view.page_index, view.page_size);
                    view.go(to, window, cx);
                },
            ))
            .child(
                div()
                    .w(px(56.0))
                    .child(form_input("pager-page-input", &self.jump)),
            )
            .child(text(format!("/ {total}")))
            .child(self.button(
                "pager-next",
                "arrow-right",
                say(common::ACTION_NEXT_PAGE_LABEL, cx),
                has_more,
                cx,
                |view, window, cx| {
                    let to = view.state.next(view.page_index, view.page_size);
                    view.go(to, window, cx);
                },
            ))
            .child(self.button(
                "pager-last",
                "chevron-right",
                say(studio::PAGER_LAST_PAGE_LABEL, cx),
                last.is_some() && !running,
                cx,
                |view, window, cx| {
                    let to = view.state.last(view.page_size);
                    view.go(to, window, cx);
                },
            ));
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2))
            .h(px(lengths::BAR_H))
            .px(px(lengths::S_4))
            .border_b_1()
            .border_color(colours::BORDER)
            .text_scale(TextSize::Sm)
            .child(self.button(
                "toolbar-refresh",
                "refresh",
                say(common::ACTION_REFRESH_LABEL, cx),
                !running,
                cx,
                |view, _, cx| view.refresh(cx),
            ))
            .child(self.button(
                "toolbar-stop",
                "debug-stop",
                say(common::ACTION_STOP_LABEL, cx),
                running,
                cx,
                |view, _, cx| view.stop(cx),
            ))
            .child(pager);
        mark("data-toolbar", bar)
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id("data-view")
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(self.head(cx))
            .child(self.toolbar(cx));
        if !self.connected(cx) && self.page.is_none() {
            return root.child(self.disconnected(cx));
        }
        if let Some(error) = &self.state.error {
            let strip = alert(AlertVariant::Error)
                .strip(true)
                .child(text(error.message.clone()));
            root = root.child(mark("error-strip", strip));
        }
        let grid = div().flex_1().min_h_0().child(self.grid.clone());
        root.child(mark("data-grid", grid))
    }
}
