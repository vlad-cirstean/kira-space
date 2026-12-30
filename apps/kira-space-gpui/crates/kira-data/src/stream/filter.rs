//! The Kafka browse filter: where to start, which partitions, and the filters used this session.

use kira_core::view::choice::view_checkbox;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_query::client::CallError;
use kira_ui::Fit;
use kira_ui::Width;
use kira_ui::panel::toolbar;
use kira_ui::style::KiraStyle as _;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Global, Pixels, Point, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::celleditor::{CellFormat, Zone, iso_utc, parse_timestamp};
use kira_ui::controls::{ButtonVariant, action_button, tool_button};
use kira_ui::forms::{field_error, form_input};
use kira_ui::overlay::{point_popover, tooltip_card};
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::bridge::{TREE_SERVICE_CHILDREN, TreeChildrenArgs};
use kira_wire::model::SavedQuery;
use serde_json::json;

use super::StreamView;
use crate::calendar::{Calendar, Opened};
use crate::paged::press;
use crate::saved_row::{Acts, saved_row};
use crate::view::{counted, say, say_with};

const HISTORY_LIMIT: usize = 20;

/// What a browse is narrowed to; partitions are kept ascending.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Applied {
    offset: Option<String>,
    partitions: Vec<i64>,
    since: Option<String>,
}

fn millis(since: &str) -> Option<i64> {
    parse_timestamp(CellFormat::Iso8601, since).map(|(ms, _)| ms)
}

impl Applied {
    pub(super) fn of(state: &Json) -> Self {
        let text = |key: &str| state.get(key).and_then(Json::as_str).map(str::to_owned);
        let partitions = state.get("partitions").and_then(Json::as_array);
        Self {
            offset: text("offsetFilter"),
            partitions: partitions
                .into_iter()
                .flatten()
                .filter_map(Json::as_i64)
                .collect(),
            since: text("timestampFilter"),
        }
    }

    pub(super) fn state(&self) -> Json {
        json!({
            "offsetFilter": self.offset,
            "partitions": self.partitions,
            "timestampFilter": self.since,
        })
    }

    /// The read filter; `None` when nothing narrows the browse.
    pub(super) fn encode(&self) -> Option<String> {
        (*self != Self::default()).then(|| {
            json!({
                "offset": self.offset,
                "partitions": self.partitions,
                "timestampMs": self.since.as_deref().and_then(millis),
            })
            .to_string()
        })
    }

    fn summary(&self, cx: &App) -> String {
        let one =
            |message, name: &str, value: &str| say_with(message, &[(name, Arg::from(value))], cx);
        let mut parts = Vec::new();
        if let Some(offset) = &self.offset {
            parts.push(one(studio::STREAM_HISTORY_OFFSET_LABEL, "value", offset));
        }
        match self.partitions.as_slice() {
            [] => {}
            [id] => parts.push(one(studio::STREAM_PARTITION_LABEL, "id", &id.to_string())),
            many => {
                let list: Vec<String> = many.iter().map(ToString::to_string).collect();
                let message = studio::STREAM_HISTORY_PARTITIONS_LABEL;
                parts.push(one(message, "list", &list.join(", ")));
            }
        }
        if let Some(since) = &self.since {
            parts.push(one(studio::STREAM_HISTORY_SINCE_LABEL, "value", since));
        }
        if parts.is_empty() {
            return say(studio::STREAM_EMPTY_FILTER_LABEL, cx).to_string();
        }
        parts.join(" · ")
    }
}

#[derive(Clone)]
struct Used {
    id: u64,
    filter: Applied,
    pinned: bool,
}

/// The filters used this session, per connection and path, newest first under the pinned ones.
#[derive(Default)]
struct FilterLog {
    lists: HashMap<(String, String), Vec<Used>>,
    next: u64,
}

impl Global for FilterLog {}

impl FilterLog {
    fn record(&mut self, scope: (String, String), filter: Applied) {
        if filter == Applied::default() {
            return;
        }
        let list = self.lists.entry(scope).or_default();
        let pinned = list.iter().any(|u| u.filter == filter && u.pinned);
        list.retain(|u| u.filter != filter);
        self.next += 1;
        list.insert(
            0,
            Used {
                id: self.next,
                filter,
                pinned,
            },
        );
        list.sort_by_key(|u| !u.pinned);
        let held = list.iter().filter(|u| u.pinned).count();
        list.truncate(HISTORY_LIMIT.max(held));
    }
}

/// The partition list where it opened; `None` while it loads.
type Partitions = (Point<Pixels>, Option<Result<Vec<i64>, CallError>>);

/// The filter row's fields and popovers.
pub(super) struct FilterRow {
    pub applied: Applied,
    offset: Entity<InputState>,
    since: Entity<InputState>,
    invalid_since: bool,
    partitions: Option<Partitions>,
    history_at: Option<Point<Pixels>>,
    /// The live boxes of the buttons that toggle a popover.
    partitions_button: Rc<Cell<Bounds<Pixels>>>,
    history_button: Rc<Cell<Bounds<Pixels>>>,
    calendar_button: Rc<Cell<Bounds<Pixels>>>,
    /// The open calendar of the since field, where it opened.
    calendar: Option<Opened>,
    _subscriptions: Vec<Subscription>,
}

fn field(
    value: Option<&str>,
    placeholder: Message,
    window: &mut Window,
    cx: &mut Context<StreamView>,
) -> (Entity<InputState>, Subscription) {
    let placeholder = say(placeholder, cx);
    let input = cx.new(|cx| {
        let mut input = InputState::new(window, cx).placeholder(placeholder);
        input.set_value(value.unwrap_or_default().to_owned(), window, cx);
        input
    });
    let typed = cx.subscribe_in(&input, window, |view, _, event, _, cx| {
        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            view.commit_fields(matches!(event, InputEvent::PressEnter { .. }), cx);
        }
    });
    (input, typed)
}

impl FilterRow {
    pub(super) fn new(state: &Json, window: &mut Window, cx: &mut Context<StreamView>) -> Self {
        let applied = Applied::of(state);
        let (offset, offset_typed) = field(
            applied.offset.as_deref(),
            studio::STREAM_OFFSET_PLACEHOLDER,
            window,
            cx,
        );
        let (since, since_typed) = field(
            applied.since.as_deref(),
            studio::CELL_EDITOR_DETECT_ISO8601_STATUS,
            window,
            cx,
        );
        Self {
            applied,
            offset,
            since,
            invalid_since: false,
            partitions: None,
            history_at: None,
            partitions_button: Rc::default(),
            history_button: Rc::default(),
            calendar_button: Rc::default(),
            calendar: None,
            _subscriptions: vec![offset_typed, since_typed],
        }
    }
}

impl StreamView {
    fn scope(&self) -> (String, String) {
        (self.connection_id.clone(), self.path.clone())
    }

    /// Applies what the fields hold; leaving a field applies only a changed value.
    fn commit_fields(&mut self, asked: bool, cx: &mut Context<Self>) {
        let typed = |input: &Entity<InputState>| {
            let value = input.read(cx).value().trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        let next = Applied {
            offset: typed(&self.filter_row.offset),
            partitions: self.filter_row.applied.partitions.clone(),
            since: typed(&self.filter_row.since),
        };
        self.filter_row.invalid_since = next.since.as_deref().is_some_and(|s| millis(s).is_none());
        if !self.filter_row.invalid_since && (asked || next != self.filter_row.applied) {
            self.apply_filter(next, cx);
        }
        cx.notify();
    }

    /// Restarts the browse: an old token would ignore the new filter.
    fn apply_filter(&mut self, filter: Applied, cx: &mut Context<Self>) {
        self.filter_row.applied = filter.clone();
        self.state.reset_tokens();
        self.state.count = None;
        self.state.count_error = None;
        self.save(cx);
        let scope = self.scope();
        cx.default_global::<FilterLog>().record(scope, filter);
        self.load(kira_studio::view_op::Move::to(0, self.page_size), cx);
    }

    /// Fills the fields with `filter` and applies it.
    fn set_filter(&mut self, filter: Applied, window: &mut Window, cx: &mut Context<Self>) {
        let row = &mut self.filter_row;
        for (input, value) in [(&row.offset, &filter.offset), (&row.since, &filter.since)] {
            let value = value.clone().unwrap_or_default();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        row.invalid_since = false;
        row.history_at = None;
        self.apply_filter(filter, cx);
    }

    fn clear_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_filter(Applied::default(), window, cx);
    }

    fn toggle_partition(&mut self, id: i64, cx: &mut Context<Self>) {
        let mut next = self.filter_row.applied.clone();
        match next.partitions.binary_search(&id) {
            Ok(at) => {
                next.partitions.remove(at);
            }
            Err(at) => next.partitions.insert(at, id),
        }
        self.apply_filter(next, cx);
    }

    fn open_partitions(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.filter_row.partitions.take().is_some() {
            cx.notify();
            return;
        }
        self.filter_row.partitions = Some((at, None));
        self.read_partitions(cx);
    }

    fn read_partitions(&mut self, cx: &mut Context<Self>) {
        let args = TreeChildrenArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            refresh: false,
        };
        let call = client::call(TREE_SERVICE_CHILDREN, (args,), cx);
        cx.spawn(async move |this, cx| {
            let found = call.wait().await.map(|found| {
                let numbers = found.nodes.iter().filter_map(|n| n.name.parse().ok());
                let mut ids: Vec<i64> = numbers.collect();
                ids.sort_unstable();
                ids
            });
            this.update(cx, |view, cx| {
                if let Some((_, list)) = &mut view.filter_row.partitions {
                    *list = Some(found);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open_calendar(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_row.calendar.take().is_some() {
            cx.notify();
            return;
        }
        let opened = Calendar::open(at, window, cx, |view: &mut Self, ms, window, cx| {
            let since = iso_utc(ms);
            view.filter_row
                .since
                .update(cx, |input, cx| input.set_value(since, window, cx));
            view.commit_fields(true, cx);
        });
        self.filter_row.calendar = Some(opened);
        cx.notify();
    }

    /// The calendar over the since field; it opens on the field's instant, else on now.
    fn calendar_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, picker, _) = self.filter_row.calendar.as_ref()?;
        let value = millis(self.filter_row.since.read(cx).value().trim());
        picker.update(cx, |picker, cx| picker.show(value, Zone::Local, cx));
        let close = cx.entity();
        let popover = point_popover("stream-filter-timestamp-calendar-popover", *at)
            .toggle(self.filter_row.calendar_button.clone())
            .child(div().wide(Width::W56).child(picker.clone()))
            .on_close(move |_, cx| {
                close.update(cx, |view, cx| {
                    view.filter_row.calendar = None;
                    cx.notify();
                });
            });
        Some(popover.into_any_element())
    }

    fn partition_label(&self, cx: &App) -> String {
        match self.filter_row.applied.partitions.as_slice() {
            [] => say(studio::STREAM_ALL_PARTITIONS_LABEL, cx).to_string(),
            [id] => {
                let id = id.to_string();
                let args = [("id", Arg::from(id.as_str()))];
                say_with(studio::STREAM_PARTITION_LABEL, &args, cx)
            }
            many => counted(studio::STREAM_PARTITIONS_LABEL, many.len() as i64, cx).to_string(),
        }
    }

    fn partition_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, list) = self.filter_row.partitions.as_ref()?;
        let view = cx.entity();
        let close = view.clone();
        let mut popover = point_popover("stream-partition-menu", *at)
            .toggle(self.filter_row.partitions_button.clone())
            .on_close(move |_, cx| {
                close.update(cx, |view, cx| {
                    view.filter_row.partitions = None;
                    cx.notify();
                });
            });
        match list {
            None => {
                let state = query_state(QueryVariant::Inline, QueryState::Loading, cx);
                popover = popover.child(state.element());
            }
            Some(Err(error)) => {
                let view = view.clone();
                let failed = query_failed(error, move |_, cx| {
                    view.update(cx, |view, cx| {
                        if let Some((_, list)) = &mut view.filter_row.partitions {
                            *list = None;
                        }
                        view.read_partitions(cx);
                    });
                });
                popover = popover.child(query_state(QueryVariant::Inline, failed, cx).element());
            }
            Some(Ok(ids)) if ids.is_empty() => {
                popover = popover.child(text(say(studio::STREAM_NO_PARTITIONS_EMPTY, cx)));
            }
            Some(Ok(ids)) => {
                for &id in ids {
                    let number = id.to_string();
                    let args = [("id", Arg::from(number.as_str()))];
                    let label = say_with(studio::STREAM_PARTITION_LABEL, &args, cx);
                    let testid = format!("stream-filter-partition-option-{id}");
                    let on = self.filter_row.applied.partitions.contains(&id);
                    let option = view_checkbox(testid, label, on, cx, move |view, _, _, cx| {
                        view.toggle_partition(id, cx);
                    });
                    popover = popover.child(option);
                }
            }
        }
        Some(popover.into_any_element())
    }

    fn history_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.filter_row.history_at?;
        let close = cx.entity();
        let mut popover = point_popover("stream-filter-history", at)
            .toggle(self.filter_row.history_button.clone())
            .on_close(move |_, cx| {
                close.update(cx, |view, cx| {
                    view.filter_row.history_at = None;
                    cx.notify();
                });
            });
        popover = popover.child(text(say(studio::COMMON_FILTER_HISTORY_PLACEHOLDER, cx)));
        let log = cx.try_global::<FilterLog>();
        let used = log
            .and_then(|log| log.lists.get(&self.scope()))
            .cloned()
            .unwrap_or_default();
        if used.is_empty() {
            let empty = say(studio::STREAM_NO_FILTER_HISTORY_EMPTY, cx);
            popover = popover.child(text(empty));
        }
        for (index, used) in used.iter().enumerate() {
            let entry = SavedQuery {
                id: used.id.to_string(),
                name: used.filter.summary(cx),
                pinned: used.pinned,
                ..SavedQuery::default()
            };
            let acts = Acts {
                apply: Self::apply_used,
                pin: |view: &mut Self, entry, _, cx| view.edit_used(&entry.id, false, cx),
                rename: None,
                delete: |view: &mut Self, entry, _, cx| view.edit_used(&entry.id, true, cx),
            };
            let row = saved_row("stream-filter-history-entry", index, &entry, acts, None, cx);
            popover = popover.child(row);
        }
        Some(popover.into_any_element())
    }

    fn apply_used(&mut self, entry: SavedQuery, window: &mut Window, cx: &mut Context<Self>) {
        let log = cx.try_global::<FilterLog>();
        let list = log.and_then(|log| log.lists.get(&self.scope()));
        let filter = list.and_then(|list| {
            let used = list.iter().find(|u| u.id.to_string() == entry.id)?;
            Some(used.filter.clone())
        });
        if let Some(filter) = filter {
            self.set_filter(filter, window, cx);
        }
    }

    /// Deletes an entry, or flips its pin.
    fn edit_used(&mut self, id: &str, delete: bool, cx: &mut Context<Self>) {
        let scope = self.scope();
        if let Some(list) = cx.default_global::<FilterLog>().lists.get_mut(&scope) {
            if delete {
                list.retain(|u| u.id.to_string() != id);
            } else if let Some(used) = list.iter_mut().find(|u| u.id.to_string() == id) {
                used.pinned = !used.pinned;
            }
        }
        cx.notify();
    }

    pub(super) fn filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.filter_row;
        let label = say(studio::COMMON_FILTER_HISTORY_PLACEHOLDER, cx);
        let view = cx.entity();
        let history = tool_button("stream-filter-history-button", "history", label)
            .bounds_into(row.history_button.clone())
            .on_press_at(move |drawn, _, cx| {
                view.update(cx, |view, cx| {
                    view.filter_row.history_at = Some(drawn.bottom_left());
                    cx.notify();
                });
            });
        let view = cx.entity();
        let partitions = action_button("stream-filter-partition")
            .icon("filter")
            .label(self.partition_label(cx))
            .variant(ButtonVariant::Toolbar)
            .tooltip(tooltip_card(say(
                studio::STREAM_PARTITION_FILTER_TOOLTIP,
                cx,
            )))
            .bounds_into(row.partitions_button.clone())
            .on_press_at(move |drawn, _, cx| {
                view.update(cx, |view, cx| view.open_partitions(drawn.bottom_left(), cx));
            });
        let clear = action_button("stream-filter-clear")
            .icon("clear-all")
            .label(say(common::ACTION_CLEAR_LABEL, cx))
            .variant(ButtonVariant::Toolbar)
            .on_press(press(cx, Self::clear_filter));
        let offset_label = say(studio::STREAM_OFFSET_LABEL, cx);
        let offset = form_input("stream-filter-offset", &row.offset)
            .prefix(offset_label.clone(), row.applied.offset.is_some())
            .label(offset_label)
            .font_data();
        let since_label = say(studio::STREAM_SINCE_LABEL, cx);
        let since = form_input("stream-filter-timestamp", &row.since)
            .prefix(since_label.clone(), row.applied.since.is_some())
            .label(since_label)
            .font_data()
            .invalid(row.invalid_since);
        let pick_tip = say(studio::COMMON_PICK_DATE_TIME_TOOLTIP, cx);
        let view = cx.entity();
        let calendar = tool_button("stream-filter-timestamp-calendar", "calendar", pick_tip)
            .bounds_into(row.calendar_button.clone())
            .on_press_at(move |drawn, window, cx| {
                view.update(cx, |view, cx| {
                    view.open_calendar(drawn.bottom_left(), window, cx);
                });
            });
        let mut bar = toolbar()
            .child(history)
            .child(offset.fit(Fit::Wide(Width::W40)))
            .child(partitions)
            .child(since.fit(Fit::Wide(Width::W40)))
            .child(calendar);
        if row.invalid_since {
            let message = say(studio::STREAM_TIMESTAMP_INVALID_ERROR, cx);
            bar = bar.child(field_error("stream-filter-timestamp-error", message));
        }
        bar = bar
            .child(clear)
            .children(self.partition_popover(cx))
            .children(self.history_popover(cx))
            .children(self.calendar_popover(cx));
        mark("stream-filter-row", bar).into_any_element()
    }
}
