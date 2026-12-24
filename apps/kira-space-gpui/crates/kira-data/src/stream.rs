//! A topic or queue: its messages a page at a time, a queue only when polled.

mod filter;
mod rows;
mod tools;
mod write;

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, SharedString, Subscription, Task, Window, div,
};
use gpui_component::input::InputState;
use kira_core::clock::Clock;
use kira_core::commands::Registration;
use kira_core::dialogs::confirm::{Question, Tone};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::layout::LayoutStore;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{TabIcon, TabKind};
use kira_i18n::Translator;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{format, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_studio::data::{self, Read};
use kira_studio::engine::EngineError;
use kira_studio::page::{Page, StreamPage};
use kira_studio::search::Scan;
use kira_studio::tree::reveal_menu;
use kira_studio::view_op::{Failed, Move, PagedState, Status};
use kira_ui::controls::{AlertVariant, alert, badge};
use kira_ui::list::ListHandle;
use kira_ui::timer::Interval;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::bridge::{TREE_SERVICE_DEFINITION, TreeDescribeArgs};
use kira_wire::model::TabRecord;
use serde_json::json;

use crate::celleditor::{self, CellPanel, PanelEvent, Selected};
use crate::find::{self, Find, FindHost, find_fields};
use crate::keyvalue::value_column;
use crate::pager::{page_size_of, sizes_up_to};
use crate::run_state::observe_ops;
use crate::view::{self, counted, patch_tab, say, say_with};

pub(crate) const KIND: &str = "stream";

/// The hide time a read-only queue poll may ask for, and what it starts at.
const VISIBILITY: std::ops::RangeInclusive<i64> = 1..=43_200;
const DEFAULT_VISIBILITY: i64 = 1;

pub(crate) struct StreamKind;

fn state_of(stored: &Json, page_size: i64) -> Json {
    let kept = |key: &str, empty: Json| stored.get(key).cloned().unwrap_or(empty);
    json!({
        "pageSize": page_size,
        "offsetFilter": kept("offsetFilter", Json::Null),
        "partitions": kept("partitions", json!([])),
        "timestampFilter": kept("timestampFilter", Json::Null),
        "columnWidths": kept("columnWidths", json!({})),
        "sqsVisibilityTimeoutSeconds": visibility_of(stored),
    })
}

fn visibility_of(state: &Json) -> i64 {
    state
        .get("sqsVisibilityTimeoutSeconds")
        .and_then(Json::as_i64)
        .filter(|seconds| VISIBILITY.contains(seconds))
        .unwrap_or(DEFAULT_VISIBILITY)
}

impl TabKind for StreamKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        let size = page_size_of(&stored, 100);
        Some(state_of(&stored, size))
    }

    fn default_state(&self) -> Json {
        state_of(&Json::Null, 100)
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        state_of(&tab.state, page_size_of(&tab.state, 100))
    }

    view::node_tab_methods!();

    fn drop_resources(&self, _: &str, _: &mut App) {}

    fn icon(&self, _tab: &TabRecord, _cx: &App) -> TabIcon {
        TabIcon::Named("broadcast".into())
    }

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

pub(crate) struct StreamView {
    tab_id: String,
    connection_id: String,
    path: String,
    tabs: Entity<TabsStore>,
    page_size: i64,
    state: PagedState,
    shown: Option<Rc<StreamPage>>,
    /// The session the page was read under.
    read_in: Option<i64>,
    /// The connection's capabilities, kept across a drop so the toolbar holds still.
    caps: Json,
    /// A read was asked for, so an empty table means an empty page.
    polled: bool,
    /// The read-only poll confirm was accepted for the hide time in the field.
    acknowledged: bool,
    visibility: i64,
    visibility_input: Entity<InputState>,
    widths: BTreeMap<String, f32>,
    selected: Option<usize>,
    /// The clicked column of the selected row, shown by the cell editor.
    column: Option<usize>,
    list: ListHandle,
    action_error: Option<String>,
    /// Only a Kafka topic draws it; a queue never sets one.
    filter_row: filter::FilterRow,
    kafka: bool,
    compose: Option<write::Compose>,
    /// A mutation is on its way.
    writing: bool,
    find: Find,
    cell_panel: Entity<CellPanel>,
    layout: Entity<LayoutStore>,
    reconnecting: bool,
    refresh_key: Option<Registration>,
    find_key: Option<Registration>,
    loading: Option<Task<()>>,
    counting: Option<Task<()>>,
    tr: Translator,
    tick: Option<Interval>,
    root_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl StreamView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cell_panel = cx.new(|cx| CellPanel::new(tab.id.clone(), true, window, cx));
        let connections = Connections::shared(cx);
        let find = Find::new(window, cx);
        let visibility = visibility_of(&tab.state);
        let visibility_input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(visibility.to_string(), window, cx);
            input
        });
        let mut subscriptions = vec![
            cx.observe(&connections, |view, _, cx| view.load_if_due(cx)),
            find.subscribe(window, cx),
            cx.subscribe_in(&cell_panel, window, |view, _, event, _, cx| {
                if matches!(event, PanelEvent::Close) {
                    view.column = None;
                    cx.notify();
                }
            }),
            cx.observe(&visibility_input, |view, _, cx| view.visibility_typed(cx)),
            SettingsStore::observe(cx),
        ];
        subscriptions.extend(observe_ops(cx));
        let saved = tab.state.get("columnWidths").and_then(Json::as_object);
        let widths = saved
            .into_iter()
            .flatten()
            .filter_map(|(column, width)| Some((column.clone(), width.as_f64()? as f32)))
            .collect();
        let default = SettingsStore::get(cx).data.default_page_size;
        let filter_row = filter::FilterRow::new(&tab.state, window, cx);
        let kafka = Connections::shared(cx)
            .read(cx)
            .record(tab.connection_id.as_deref().unwrap_or_default())
            .is_some_and(|r| r.kind == "kafka");
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id: tab.connection_id.clone().unwrap_or_default(),
            path: tab.path.clone(),
            tabs,
            page_size: page_size_of(&tab.state, default),
            state: PagedState::default(),
            shown: None,
            read_in: None,
            caps: Json::Null,
            polled: false,
            acknowledged: false,
            visibility,
            visibility_input,
            widths,
            selected: None,
            column: None,
            list: ListHandle::new(),
            action_error: None,
            filter_row,
            kafka,
            compose: None,
            writing: false,
            find,
            cell_panel,
            layout,
            reconnecting: false,
            refresh_key: None,
            find_key: None,
            loading: None,
            counting: None,
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
            root_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        view.load_if_due(cx);
        view
    }

    /// A queue hands out messages only when asked to.
    fn batch(&self) -> bool {
        self.caps["pagination"] == "batch"
    }

    fn read_only(&self, cx: &mut App) -> bool {
        let all = Connections::shared(cx);
        all.read(cx)
            .record(&self.connection_id)
            .is_some_and(|r| r.read_only)
    }

    /// The shown page no longer reflects a live connection.
    fn stale(&self, cx: &mut App) -> bool {
        self.shown.is_some() && view::outdated(&self.connection_id, self.read_in, cx)
    }

    fn take_caps(&mut self, cx: &mut Context<Self>) {
        let all = Connections::shared(cx);
        let Some(state) = all.read(cx).state(&self.connection_id) else {
            return;
        };
        if !state.caps.is_object() {
            return;
        }
        self.caps = state.caps.clone();
        let max = self.caps["maxPageSize"].as_i64();
        if let Some(largest) = sizes_up_to(max).last()
            && self.page_size > largest
        {
            self.page_size = largest;
            self.save(cx);
        }
    }

    fn load_if_due(&mut self, cx: &mut Context<Self>) {
        self.take_caps(cx);
        let idle = self.state.status == Status::Idle;
        if idle
            && !self.batch()
            && self.shown.is_none()
            && self.loading.is_none()
            && view::connected(&self.connection_id, cx)
        {
            self.load(Move::to(0, self.page_size), cx);
        }
        cx.notify();
    }

    /// A read-only queue poll carries its hide time; every other read the browse filter.
    fn read_filter(&self, cx: &mut App) -> Option<String> {
        if self.batch() && self.read_only(cx) {
            return Some(json!({ "visibilityTimeoutSeconds": self.visibility }).to_string());
        }
        self.filter_row.applied.encode()
    }

    fn load(&mut self, to: Move, cx: &mut Context<Self>) {
        // The backend keeps reading a superseded request.
        self.stop(cx);
        self.polled = true;
        let op_id = self.state.begin();
        let read = Read {
            op_id: op_id.clone(),
            tab_id: self.tab_id.clone(),
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            projection: None,
            filter: self.read_filter(cx),
            sort: None,
            page_size: self.page_size,
            cursor: to.cursor,
        };
        let reply = data::read(&read, cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                view.landed(&op_id, reply, cx);
                view.loading = None;
            })
            .ok();
        }));
        cx.notify();
    }

    fn landed(&mut self, op_id: &str, reply: Result<Page, EngineError>, cx: &mut Context<Self>) {
        let error = match reply {
            Ok(Page::Stream(page)) => {
                if self.state.apply(op_id, &page.position) {
                    self.selected = None;
                    self.column = None;
                    self.read_in = view::session(&self.connection_id, cx);
                    self.shown = Some(Rc::new(*page));
                    find::rescan(self, cx);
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
            && self.state.fail(op_id, error) == Failed::Superseded
        {
            return;
        }
        cx.notify();
    }

    fn save(&self, cx: &mut Context<Self>) {
        let mut patch = self.filter_row.applied.state();
        let rest = json!({
            "pageSize": self.page_size,
            "columnWidths": self.widths,
            "sqsVisibilityTimeoutSeconds": self.visibility,
        });
        if let (Some(patch), Json::Object(rest)) = (patch.as_object_mut(), rest) {
            patch.extend(rest);
        }
        patch_tab(&self.tabs, &self.tab_id, KIND, &patch, cx);
    }

    /// Drops the cursor of the old size. A queue takes the new one on its next poll.
    fn set_page_size(&mut self, size: i64, _: &mut Window, cx: &mut Context<Self>) {
        self.page_size = size;
        self.state.reset_tokens();
        self.save(cx);
        if !self.batch() && self.polled {
            self.load(Move::to(0, size), cx);
        }
        cx.notify();
    }

    fn next_page(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.state.next(0, self.page_size) {
            self.load(to, cx);
        }
    }

    /// Drops the cached page, then reads: a second poll would otherwise get the first's.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        let dropped = data::invalidate(&self.connection_id, &self.path, None, cx);
        cx.spawn(async move |this, cx| {
            // A failed invalidation shows as the read's own error, or not at all.
            dropped.await.ok();
            this.update(cx, |view, cx| {
                view.load(Move::to(0, view.page_size), cx);
            })
            .ok();
        })
        .detach();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !view::connected(&self.connection_id, cx) {
            self.reconnect(cx);
        } else if !self.batch() {
            self.fetch(cx);
        }
    }

    fn visibility_typed(&mut self, cx: &mut Context<Self>) {
        if let Some(seconds) = self.typed_visibility(cx)
            && seconds != self.visibility
        {
            self.visibility = seconds;
            // The confirm names the hide time, so the next poll asks again.
            self.acknowledged = false;
            self.save(cx);
        }
        cx.notify();
    }

    fn typed_visibility(&self, cx: &App) -> Option<i64> {
        let typed = self.visibility_input.read(cx).value();
        typed.trim().parse().ok().filter(|s| VISIBILITY.contains(s))
    }

    fn poll_blocked(&self, cx: &mut App) -> bool {
        self.batch() && self.read_only(cx) && self.typed_visibility(cx).is_none()
    }

    /// How long a received message stays hidden, in the largest whole unit.
    fn hide_duration(&self, cx: &App) -> String {
        let (message, count) = match self.visibility {
            s if s % 3600 == 0 => (studio::STREAM_HOURS_STATUS, s / 3600),
            s if s % 60 == 0 => (studio::STREAM_MINUTES_STATUS, s / 60),
            s => (studio::STREAM_SECONDS_STATUS, s),
        };
        counted(message, count, cx).to_string()
    }

    /// `None`: unread. `Some(None)`: the queue has no redrive policy.
    fn redrive_sentence(limit: Option<Option<i64>>, cx: &App) -> String {
        match limit {
            None => say(studio::STREAM_REDRIVE_UNKNOWN_DESCRIPTION, cx).to_string(),
            Some(None) => say(studio::STREAM_REDRIVE_NONE_DESCRIPTION, cx).to_string(),
            Some(Some(count)) => {
                counted(studio::STREAM_REDRIVE_LIMIT_DESCRIPTION, count, cx).to_string()
            }
        }
    }

    fn page_limit(&self) -> Option<i64> {
        self.shown.as_ref()?.max_receive_count.map(i64::from)
    }

    /// A read-only queue names what a poll does to other consumers before the first one.
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.poll_blocked(cx) {
            return;
        }
        if !self.batch() || !self.read_only(cx) || self.acknowledged {
            self.fetch(cx);
            return;
        }
        if let Some(limit) = self.page_limit() {
            self.ask_poll(Some(Some(limit)), window, cx);
            return;
        }
        // The first confirm precedes any page: the limit comes from the queue's attributes.
        let args = TreeDescribeArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            refresh: false,
            tab_id: Some(self.tab_id.clone()),
        };
        let definition = client::call(TREE_SERVICE_DEFINITION, (args,), cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let reply = definition.wait().await;
            let limit = reply.ok().and_then(|reply| {
                let sections = reply.definition.sections;
                let mut rows = sections.iter().flat_map(|s| &s.rows);
                let Some(row) = rows.find(|r| r.name == "RedrivePolicy") else {
                    return Some(None);
                };
                let policy: Json = serde_json::from_str(&row.value).ok()?;
                let count = &policy["maxReceiveCount"];
                let count = count
                    .as_i64()
                    .or_else(|| count.as_str().and_then(|text| text.parse().ok()));
                count.map(Some)
            });
            cx.update(|cx| {
                view::on_view(this, handle, cx, move |view, window, cx| {
                    view.ask_poll(limit, window, cx);
                });
            });
        })
        .detach();
    }

    fn ask_poll(
        &mut self,
        limit: Option<Option<i64>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let duration = self.hide_duration(cx);
        let body = say_with(
            studio::STREAM_POLL_CONFIRM_BODY,
            &[("duration", duration.as_str().into())],
            cx,
        );
        let question = Question {
            title: say(studio::STREAM_POLL_CONFIRM_TITLE, cx).to_string(),
            message: join_sentences(&[&body, &Self::redrive_sentence(limit, cx)]),
            confirm_label: say(studio::STREAM_POLL_LABEL, cx).to_string(),
            tone: Tone::Primary,
            secondary_label: String::new(),
            run: None,
        };
        view::confirm(question, window, cx, |view, _, cx| {
            view.acknowledged = true;
            view.fetch(cx);
        });
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let (stamp, refresh) = self.state.begin_count();
        let filter = self.filter_row.applied.encode();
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

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.state.op_id.clone() {
            data::cancel(&op_id, cx);
        }
    }

    /// Back to nothing read.
    fn drop_page(&mut self) {
        self.loading = None;
        self.state = PagedState::default();
        self.shown = None;
        self.polled = false;
        self.selected = None;
        self.column = None;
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
                self.drop_page();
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

    /// The clicked value as the cell editor describes it.
    fn selected_cell(&self, cx: &mut App) -> Option<Selected> {
        let page = self.shown.as_ref()?;
        let (row, column) = (self.selected?, self.column?);
        if row >= page.row_count {
            return None;
        }
        let (name, chunk) = rows::column(page, column);
        let binary = chunk.is_binary(row);
        let data_type = if binary { "base64" } else { "text" };
        let mut described = value_column(name.to_owned(), data_type.to_owned());
        described.nullable = chunk.is_null(row);
        let value = (!chunk.is_null(row)).then(|| chunk.text(row).into_owned());
        let mut cell = Selected::of(
            &self.connection_id,
            &self.path,
            page,
            (row, 0),
            &described,
            value,
        );
        cell.truncated = name == "body" && chunk.is_truncated(row);
        cell.has_primary_key = true;
        cell.stale = self.stale(cx);
        Some(cell)
    }

    fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.open {
            find::close(self, window, cx);
        } else {
            find::open(self, window, cx);
        }
    }

    /// The page rows drawn: all of them, or what the search leaves.
    fn drawn_rows(&self) -> Vec<usize> {
        let count = self.shown.as_ref().map_or(0, |p| p.row_count);
        self.find.filtered().unwrap_or_else(|| (0..count).collect())
    }

    fn head(&self, cx: &mut App) -> AnyElement {
        let name = self
            .path
            .split_once(':')
            .map_or(self.path.as_str(), |p| p.1);
        let target = mark("stream-target", div().child(text(name.to_owned())));
        let mut rest = vec![target.into_any_element()];
        let hidden = self
            .shown
            .as_ref()
            .and_then(|p| p.visibility_timeout_seconds);
        if let Some(seconds) = hidden {
            let message = if self.batch() && self.read_only(cx) {
                studio::STREAM_VISIBILITY_QUEUE_STATUS
            } else {
                studio::STREAM_VISIBILITY_STATUS
            };
            let seconds = [("seconds", i64::from(seconds).into())];
            let time = say_with(format::DURATION_SECONDS_COMPACT, &seconds, cx);
            let label = say_with(message, &[("time", time.as_str().into())], cx);
            let chip = badge("stream-visibility-badge").label(label);
            rest.push(mark("stream-visibility-timeout", div().child(chip)).into_any_element());
        }
        view::view_head(&self.connection_id, name, "broadcast", rest, cx)
    }

    /// What a poll does to the queue's other consumers.
    fn poll_warning(&self, cx: &mut App) -> Option<AnyElement> {
        if !self.batch() {
            return None;
        }
        let mut message = if self.read_only(cx) {
            let duration = self.hide_duration(cx);
            say_with(
                studio::STREAM_POLL_WARNING_READ_ONLY_DESCRIPTION,
                &[("duration", duration.as_str().into())],
                cx,
            )
        } else {
            say(studio::STREAM_POLL_WARNING_CONSUME_DESCRIPTION, cx).to_string()
        };
        if let Some(limit) = self.page_limit() {
            let redrive = Self::redrive_sentence(Some(Some(limit)), cx);
            message = format!("{message} {redrive}");
        }
        let strip = alert(AlertVariant::Warn).strip(true).child(text(message));
        Some(mark("stream-poll-warning", strip).into_any_element())
    }

    fn errors(&self) -> impl Iterator<Item = gpui::Div> {
        let read = self
            .state
            .error
            .as_ref()
            .filter(|_| self.state.status == Status::Error);
        [
            ("stream-error", read.map(|e| e.message.clone())),
            ("stream-action-error", self.action_error.clone()),
        ]
        .into_iter()
        .filter_map(|(testid, message)| {
            let strip = alert(AlertVariant::Error).strip(true).child(text(message?));
            Some(div().child(mark(testid, strip)))
        })
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().size_full();
        if self.stale(cx) {
            body = body.child(view::stale_strip(
                "stream-stale",
                "stream-stale-reconnect",
                studio::COMMON_RECONNECT_AND_LOAD_LABEL,
                self.reconnecting,
                Self::reconnect,
                cx,
            ));
        }
        body = body.children(self.poll_warning(cx)).children(self.errors());
        let selected = self.selected_cell(cx);
        self.cell_panel
            .update(cx, |panel, cx| panel.show(selected, window, cx));
        let main = if !view::connected(&self.connection_id, cx) && self.shown.is_none() {
            let panel = view::disconnected_panel(
                "stream-reconnect-load",
                self.reconnecting,
                Self::reconnect,
                cx,
            );
            mark("stream-reconnect", div().size_full().child(panel)).into_any_element()
        } else {
            self.table(cx)
        };
        let body = body
            .children(find::bar(self, cx))
            .child(div().flex_1().min_h_0().child(main))
            .children(self.compose_popover(cx));
        celleditor::dock(body.into_any_element(), &self.cell_panel, &self.layout, cx)
    }
}

impl FindHost for StreamView {
    const PREFIX: &'static str = "stream-";

    find_fields!();

    fn find_rows(&self) -> Option<usize> {
        self.shown.as_ref().map(|p| p.row_count)
    }

    fn find_step(&self, scan: &mut Scan) {
        if let Some(page) = &self.shown {
            scan.step(page.row_count, rows::COLUMNS, |row, column| {
                let (_, chunk) = rows::column(page, column);
                (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
            });
        }
    }

    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        Some((row, column))
    }

    fn find_reveal(&mut self, row: usize, _column: usize, cx: &mut Context<Self>) {
        self.list.reveal(row.to_string());
        cx.notify();
    }

    fn find_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.root_focus.clone().focus(window, cx);
    }

    fn find_redraw(&mut self, _keep: bool, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Render for StreamView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.find_key = Some(view::command(
            ShortcutId::ViewFind,
            Self::toggle_find,
            window,
            cx,
        ));
        self.refresh_key = Some(view::command(
            ShortcutId::ViewRefresh,
            |view: &mut Self, _, cx| view.refresh(cx),
            window,
            cx,
        ));
        let root = div()
            .key_context("KiraView")
            .track_focus(&self.root_focus)
            .flex()
            .flex_col()
            .size_full()
            .child(self.head(cx))
            .child(self.toolbar(cx))
            .children(self.kafka.then(|| self.filter_bar(cx)));
        let body = self.body(window, cx);
        let root = root.child(div().flex_1().min_h_0().flex().flex_col().child(body));
        mark("stream-view", root).data("path", self.path.clone())
    }
}
