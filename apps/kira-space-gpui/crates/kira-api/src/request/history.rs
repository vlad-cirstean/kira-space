//! A request's history list: the recorded sends, one of which can be viewed. Each protocol gives
//! its calls, its texts and its rows.

use kira_ui::ScrollThumbs as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, ParentElement as _, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, format};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, EmptyState, action_button, alert, empty_state,
};
use kira_ui::forms::search_field;
use kira_ui::list::{NavAction, NavRow, navigate};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use serde::de::DeserializeOwned;

use super::{Draft as _, RequestView, ask, filter_input, plain_bar, pressed};

/// The backend trims a scope to this many entries.
const PER_SCOPE_LIMIT: usize = 30;

/// A recorded entry, as the list reads it.
pub(crate) trait Recorded: DeserializeOwned + 'static {
    fn id(&self) -> &str;
    /// The stored time of the send.
    fn at(&self) -> &str;
}

/// A recorded entry's full snapshot.
pub(crate) trait Snapshot: DeserializeOwned + 'static {
    fn entry_id(&self) -> &str;
}

pub(crate) struct HistoryList<E, S> {
    pub entries: Vec<(E, Entity<RelativeTime>)>,
    /// The entry shown instead of the live answer.
    pub viewing: Option<Rc<S>>,
    /// The request and recorded send count the list was read for.
    read: Option<(String, u64)>,
    /// The newest list read and entry view asked for: older answers are dropped.
    listed: u64,
    viewed: u64,
    filter: Entity<InputState>,
    pub error: Option<String>,
    /// A focus handle per entry id, so the arrows can move between rows.
    focus: HashMap<String, FocusHandle>,
    /// The entry in the tab order.
    stop: RefCell<Option<String>>,
    _subscription: Subscription,
}

impl<E: Recorded, S: Snapshot> HistoryList<E, S> {
    pub(crate) fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let (filter, subscription) =
            filter_input(studio::COMMON_FILTER_HISTORY_PLACEHOLDER, window, cx);
        Self {
            entries: Vec::new(),
            viewing: None,
            read: None,
            listed: 0,
            viewed: 0,
            filter,
            error: None,
            focus: HashMap::new(),
            stop: RefCell::new(None),
            _subscription: subscription,
        }
    }

    /// Back to the live answer; an entry still on the way no longer covers it.
    pub(crate) fn show_live(&mut self) {
        self.viewing = None;
        self.viewed += 1;
    }

    pub(crate) fn viewing_id(&self) -> Option<&str> {
        self.viewing.as_ref().map(|s| s.entry_id())
    }

    fn keep_focus(&mut self, cx: &mut App) {
        let mut held = std::mem::take(&mut self.focus);
        self.focus = self
            .entries
            .iter()
            .map(|(e, _)| {
                let id = e.id();
                let handle = held.remove(id).unwrap_or_else(|| cx.focus_handle());
                (id.to_owned(), handle)
            })
            .collect();
    }

    /// Keeps the stop on a shown entry, the first when it left.
    fn settle_stop(&self, shown: &[String]) {
        let mut stop = self.stop.borrow_mut();
        if !stop.as_ref().is_some_and(|id| shown.contains(id)) {
            *stop = shown.first().cloned();
        }
    }
}

/// One protocol's test ids.
pub(crate) struct HistoryIds {
    pub list: &'static str,
    pub clear: &'static str,
    pub error: &'static str,
    pub empty: &'static str,
    pub filter: &'static str,
    pub filter_empty: &'static str,
    pub scroll: &'static str,
    pub cap_note: &'static str,
    pub delete: &'static str,
    pub row: &'static str,
    pub hint: &'static str,
}

/// One protocol's words.
pub(crate) struct HistoryTexts {
    /// Takes `count`.
    pub count: Message,
    pub clear_title: Message,
    pub clear_body: Message,
    /// Takes `limit`.
    pub cap_note: Message,
    /// Takes `count`.
    pub view: Message,
    /// The empty answer pane.
    pub empty: Message,
}

pub(crate) trait HistoryHost: RequestView {
    type Entry: Recorded;
    type Snapshot: Snapshot;
    const IDS: HistoryIds;
    const TEXTS: HistoryTexts;

    fn history(&self) -> &HistoryList<Self::Entry, Self::Snapshot>;
    fn history_mut(&mut self) -> &mut HistoryList<Self::Entry, Self::Snapshot>;
    fn list_call(
        &self,
        item_id: String,
        tab_id: String,
        cx: &App,
    ) -> client::Call<Vec<Self::Entry>>;
    fn clear_call(&self, item_id: String, tab_id: String, cx: &App) -> client::Call<()>;
    fn get_call(id: String, cx: &App) -> client::Call<Self::Snapshot>;
    fn delete_call(id: String, cx: &App) -> client::Call<()>;
    /// Brings the viewed entry on screen.
    fn reveal_viewed(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn entries_read(&mut self) {}
    fn matches(entry: &Self::Entry, when: &str, query: &str) -> bool;
    fn history_rows(
        &self,
        shown: Vec<&(Self::Entry, Entity<RelativeTime>)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement>;
    fn history_empty(&self, cx: &App) -> EmptyState;
    fn history_bar_extra(&self, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    /// The item and tab the backend files this request's sends under.
    fn scope_of(&self) -> (String, String) {
        let item = self.core().state.item_id().unwrap_or_default();
        (item.to_owned(), self.tab_id().to_owned())
    }

    /// Reads the list once per request and recorded send.
    fn follow_history(&mut self, sends: u64, cx: &mut Context<Self>) {
        let want = (self.scope_of().0, sends);
        if self.history().read.as_ref() == Some(&want) {
            return;
        }
        self.history_mut().read = Some(want);
        self.read_history(cx);
    }

    fn read_history(&mut self, cx: &mut Context<Self>) {
        let (item_id, tab_id) = self.scope_of();
        let call = self.list_call(item_id, tab_id, cx);
        self.history_mut().listed += 1;
        let asked = self.history().listed;
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                if view.history().listed != asked {
                    return;
                }
                match answer {
                    Ok(entries) => {
                        view.history_mut().error = None;
                        view.history_mut().entries = entries
                            .into_iter()
                            .map(|e| {
                                let at = history_at(e.at());
                                (e, cx.new(|cx| RelativeTime::new(at, cx)))
                            })
                            .collect();
                        view.history_mut().keep_focus(cx);
                        view.entries_read();
                    }
                    Err(error) => view.history_mut().error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn view_entry(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let call = Self::get_call(id, cx);
        self.history_mut().viewed += 1;
        let asked = self.history().viewed;
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                if view.history().viewed != asked {
                    return;
                }
                match answer {
                    Ok(snapshot) => {
                        view.history_mut().viewing = Some(Rc::new(snapshot));
                        view.history_mut().error = None;
                    }
                    Err(error) => view.history_mut().error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        // Else nothing visibly happens.
        self.reveal_viewed(window, cx);
    }

    fn back_to_latest(&mut self, cx: &mut Context<Self>) {
        self.history_mut().show_live();
        cx.notify();
    }

    /// Waits for a delete, then reads the list again and stops showing what `dropped` covers (all,
    /// when `None`).
    fn await_written(
        &mut self,
        call: client::Call<()>,
        dropped: Option<String>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let answer: Result<(), CallError> = call.wait().await;
            this.update(cx, |view, cx| match answer {
                Ok(()) => {
                    if dropped
                        .as_deref()
                        .is_none_or(|id| view.history().viewing_id() == Some(id))
                    {
                        view.history_mut().show_live();
                    }
                    view.read_history(cx);
                }
                Err(error) => {
                    view.history_mut().error = Some(error_text(&error));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        let (item_id, tab_id) = self.scope_of();
        let call = self.clear_call(item_id, tab_id, cx);
        self.await_written(call, None, cx);
    }

    fn open_history_pane(&mut self, window: &mut Window, cx: &mut Context<Self>);

    /// The empty answer pane, offering a look at what was recorded.
    fn empty_answer(&self, cx: &mut Context<Self>) -> AnyElement {
        let empty = empty_state(t(cx, Self::TEXTS.empty, &[])).icon("arrow-right");
        let count = self.history().entries.len();
        if count == 0 {
            return empty.into_any_element();
        }
        let label = t(cx, Self::TEXTS.view, &[("count", Arg::from(count as i64))]);
        let link = action_button(Self::IDS.hint)
            .label(label)
            .variant(ButtonVariant::Link)
            .on_press(pressed(cx.weak_entity(), Self::open_history_pane));
        empty.child(link).into_any_element()
    }

    fn history_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let held = self.history().entries.len();
        let count = t(cx, Self::TEXTS.count, &[("count", Arg::from(held as i64))]);
        let view = cx.weak_entity();
        let clear = action_button(Self::IDS.clear)
            .icon("clear-all")
            .label(t(cx, common::ACTION_CLEAR_HISTORY_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(held == 0)
            .on_press(move |window, cx| {
                let view = view.clone();
                ask_clear(
                    Self::TEXTS.clear_title,
                    Self::TEXTS.clear_body,
                    move |cx| {
                        view.update(cx, |view, cx| view.clear_history(cx)).ok();
                    },
                    window,
                    cx,
                );
            });
        plain_bar()
            .child(
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(count)),
            )
            .child(div().flex_1())
            .children(self.history_bar_extra(cx))
            .child(clear)
            .into_any_element()
    }

    fn history_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let ids = Self::IDS;
        let history = self.history();
        let mut column = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.history_bar(cx));
        if let Some(error) = history.error.clone() {
            column = column.child(mark(
                ids.error,
                div().child(alert(AlertVariant::Error).child(text(error))),
            ));
        }
        if history.entries.is_empty() {
            column = column.child(mark(ids.empty, div().child(self.history_empty(cx))));
            return mark(ids.list, column).into_any_element();
        }
        column = column.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
            ids.filter,
            &history.filter,
            t(cx, studio::COMMON_FILTER_HISTORY_PLACEHOLDER, &[]),
            t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
        )));
        let query = history.filter.read(cx).value().trim().to_owned();
        let shown: Vec<_> = history
            .entries
            .iter()
            .filter(|(e, at)| Self::matches(e, &at.read(cx).text(cx), &query))
            .collect();
        if shown.is_empty() {
            let empty = empty_state(t(cx, common::STATE_NO_MATCHES_EMPTY, &[])).icon("search");
            column = column.child(mark(ids.filter_empty, div().child(empty)));
        }
        let order: Vec<String> = shown.iter().map(|(e, _)| e.id().to_owned()).collect();
        history.settle_stop(&order);
        let rows = self.history_rows(shown, cx);
        column = column.child(
            div()
                .id(ids.scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .on_key_down(cx.listener(move |view, event, window, cx| {
                    view.history_key(&order, event, window, cx);
                }))
                .children(rows)
                .thumbs(),
        );
        column = column.children(cap_note(
            ids.cap_note,
            Self::TEXTS.cap_note,
            history.entries.len(),
            cx,
        ));
        mark(ids.list, column).into_any_element()
    }

    /// Arrows, Home and End move between the shown entries; Enter views the focused one.
    fn history_key(
        &mut self,
        ids: &[String],
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history = self.history();
        let focused = ids
            .iter()
            .position(|id| history.focus.get(id).is_some_and(|h| h.is_focused(window)));
        let Some(at) = focused else {
            return;
        };
        let key = event.keystroke.key.as_str();
        if key == "enter" {
            self.view_entry(ids[at].clone(), window, cx);
            cx.stop_propagation();
            return;
        }
        let rows: Vec<NavRow> = ids
            .iter()
            .map(|_| NavRow {
                disabled: false,
                depth: 0,
                has_children: false,
                expanded: false,
            })
            .collect();
        if let NavAction::Move(to) = navigate(&rows, Some(at), key, false) {
            if let Some(handle) = history.focus.get(&ids[to]) {
                handle.focus(window, cx);
            }
            history.stop.replace(Some(ids[to].clone()));
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// The delete button of the row for entry `id`.
    fn entry_delete(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let id = id.to_owned();
        action_button(Self::IDS.delete)
            .icon("trash")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(t(cx, common::ACTION_DELETE_LABEL, &[])))
            .on_press(move |_, cx: &mut App| {
                cx.stop_propagation();
                view.update(cx, |view, cx| {
                    let call = Self::delete_call(id.clone(), cx);
                    view.await_written(call, Some(id.clone()), cx);
                })
                .ok();
            })
            .into_any_element()
    }

    /// A row that views its entry when picked.
    fn entry_row(&self, id: &str, row: Stateful<Div>, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.history().viewing_id() == Some(id);
        let view = cx.weak_entity();
        let id = id.to_owned();
        let pick = id.clone();
        let mut row = row.cursor_pointer().on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.view_entry(pick.clone(), window, cx))
                .ok();
        });
        if selected {
            row = row.bg(colours::SELECT.hsla());
        }
        let history = self.history();
        let stop = history.stop.borrow().as_deref() == Some(id.as_str());
        let mut marked = mark(Self::IDS.row, {
            match history.focus.get(&id) {
                Some(handle) => row.track_focus(&handle.clone().tab_stop(stop).tab_index(0)),
                None => row,
            }
        });
        if let Some(handle) = history.focus.get(&id) {
            marked = marked.focus(handle);
        }
        marked
            .data("tabindex", if stop { "0" } else { "-1" })
            .data("selected", if selected { "true" } else { "false" })
            .into_any_element()
    }
}

/// Asks before a history is emptied.
fn ask_clear(
    title: Message,
    body: Message,
    run: impl FnOnce(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let body = t(cx, body, &[]);
    let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
    let question = ask::danger(
        t(cx, title, &[]),
        &[&body, &irreversible],
        t(cx, common::ACTION_CLEAR_LABEL, &[]),
    );
    ask::confirm(question, run, || {}, window, cx);
}

/// The note under a list the backend has started to trim.
fn cap_note(testid: &'static str, note: Message, held: usize, cx: &App) -> Option<AnyElement> {
    if held < PER_SCOPE_LIMIT {
        return None;
    }
    let limit = format::count(kira_core::clock::Clock::locale(cx), PER_SCOPE_LIMIT as i64);
    let note = t(cx, note, &[("limit", Arg::from(limit))]);
    Some(
        mark(
            testid,
            div()
                .flex_none()
                .px(px(lengths::S_3))
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(note)),
        )
        .into_any_element(),
    )
}
