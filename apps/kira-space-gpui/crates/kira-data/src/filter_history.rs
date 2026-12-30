//! The filter history popover of a data view: saved filters (pin, rename, delete) over the recent
//! ones.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, Context, IntoElement, Pixels, Point, Window};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_ui::controls::{ActionButton, ButtonVariant, action_button, clipped_tip, tool_button};
use kira_ui::list::list_row;
use kira_ui::overlay::{point_popover, tooltip_card};
use kira_ui::text;
use kira_wire::bridge::{
    QUERIES_SERVICE_HISTORY_LIST, QUERIES_SERVICE_HISTORY_RECORD, QUERIES_SERVICE_LIST,
    QUERIES_SERVICE_SAVE, QueriesHistoryListArgs, QueriesHistoryRecordArgs, QueriesListArgs,
    QueriesSaveArgs,
};
use kira_wire::model::{FilterBody, FilterHistoryEntry, SavedQuery, SortSpec};

use crate::saved_row::{
    Acts, Guarded, NamePrompt, Naming, delete_saved, saved_row, touch_saved, update_saved,
};
use crate::view::say;

/// A view whose applied query the popover keeps and sets.
/// [`HistoryHost`] over a view's own fields; `$query` turns the picked filter into what the view's
/// `set_query` takes.
macro_rules! history_fields {
    ($query:expr) => {
        fn history(&self) -> &History {
            &self.history
        }

        fn history_mut(&mut self) -> &mut History {
            &mut self.history
        }

        fn scope(&self) -> (String, String) {
            (self.connection_id.clone(), self.path.clone())
        }

        fn apply(
            &mut self,
            filter: Option<String>,
            sort: Option<SortSpec>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.set_query($query(filter), sort, window, cx);
            self.revert_query(window, cx);
        }
    };
}
pub(crate) use history_fields;

pub(crate) trait HistoryHost: Sized + 'static {
    fn history(&self) -> &History;
    fn history_mut(&mut self) -> &mut History;
    /// The connection and the path the lists belong to.
    fn scope(&self) -> (String, String);
    /// The applied filter and sort.
    fn applied(&self) -> (Option<String>, Option<SortSpec>);
    fn apply(
        &mut self,
        filter: Option<String>,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn history_failed(&mut self, error: String);

    /// Keeps the applied query in the recent list; the server drops an empty one.
    fn record_history(&self, cx: &mut Context<Self>) {
        let ((connection_id, path), (filter, sort)) = (self.scope(), self.applied());
        let args = QueriesHistoryRecordArgs {
            connection_id,
            path,
            r#where: filter,
            order_by: sort,
        };
        let call = client::call(QUERIES_SERVICE_HISTORY_RECORD, (args,), cx);
        // A lost history entry is not worth a message over the view.
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
    }

    fn open_history(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.history_mut().at = Some(at);
        load(self, cx);
    }
}

#[derive(Default)]
pub(crate) struct History {
    at: Option<Point<Pixels>>,
    saved: Vec<SavedQuery>,
    recent: Vec<FilterHistoryEntry>,
    naming: Option<NamePrompt>,
    /// The live box of the button that toggles the popover.
    pub(crate) button: Rc<Cell<Bounds<Pixels>>>,
}

impl History {
    pub(crate) fn is_open(&self) -> bool {
        self.at.is_some()
    }
}

fn summary(filter: Option<&str>, sort: Option<&SortSpec>) -> Option<String> {
    let order = sort.and_then(|sort| match &sort.text {
        Some(text) if sort.kind == "text" => Some(text.clone()),
        _ => (!sort.terms.is_empty()).then(|| {
            let terms = sort.terms.iter();
            let terms = terms.map(|t| format!("{} {}", t.column, t.direction.to_uppercase()));
            terms.collect::<Vec<_>>().join(", ")
        }),
    });
    let parts: Vec<String> = [
        filter.map(|f| format!("WHERE {f}")),
        order.map(|o| format!("ORDER BY {o}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" / "))
}

fn load<H: HistoryHost>(view: &mut H, cx: &mut Context<H>) {
    let (connection_id, path) = view.scope();
    let saved = QueriesListArgs {
        connection_id: connection_id.clone(),
        path: path.clone(),
    };
    let recent = QueriesHistoryListArgs {
        connection_id,
        path,
        limit: 20,
    };
    let saved = client::call(QUERIES_SERVICE_LIST, (saved,), cx);
    let recent = client::call(QUERIES_SERVICE_HISTORY_LIST, (recent,), cx);
    cx.spawn(async move |this, cx| {
        let saved = saved.wait().await;
        let recent = recent.wait().await;
        this.update(cx, |view, cx| {
            match (saved, recent) {
                (Ok(saved), Ok(recent)) => {
                    view.history_mut().saved = saved;
                    view.history_mut().recent = recent;
                }
                (Err(error), _) | (_, Err(error)) => {
                    view.history_failed(error_text(&error));
                }
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

fn close_history<H: HistoryHost>(view: &mut H, cx: &mut Context<H>) {
    view.history_mut().at = None;
    view.history_mut().naming = None;
    cx.notify();
}

fn apply_entry<H: HistoryHost>(
    view: &mut H,
    filter: Option<String>,
    sort: Option<SortSpec>,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    close_history(view, cx);
    view.apply(filter, sort, window, cx);
}

fn apply_saved<H: HistoryHost>(
    view: &mut H,
    entry: &SavedQuery,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let body: FilterBody = match serde_json::from_value(entry.body.clone()) {
        Ok(body) => body,
        Err(error) => {
            view.history_failed(error.to_string());
            return;
        }
    };
    touch_saved(entry.id.clone(), cx);
    apply_entry(view, body.r#where, body.order_by, window, cx);
}

/// Runs a saved-list write, then reads the lists again.
fn written<H: HistoryHost, R: 'static>(
    reply: impl Future<Output = Result<R, CallError>> + 'static,
    cx: &mut Context<H>,
) {
    cx.spawn(async move |this, cx| {
        let reply = reply.await;
        this.update(cx, |view, cx| {
            if let Err(error) = reply {
                view.history_failed(error_text(&error));
            }
            load(view, cx);
        })
        .ok();
    })
    .detach();
}

/// Renames or pins `entry` as it was shown, asking first when another window changed it.
fn update<H: HistoryHost>(
    entry: &SavedQuery,
    name: Option<String>,
    pinned: Option<bool>,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    update_saved(entry, name, pinned, window, cx, |view, outcome, cx| {
        match outcome {
            Guarded::Asking => return,
            Guarded::Written | Guarded::Declined => {}
            Guarded::Failed(error) => view.history_failed(error),
        }
        load(view, cx);
    });
}

fn name_prompt<H: HistoryHost>(view: &mut H, of: Naming, window: &mut Window, cx: &mut Context<H>) {
    view.history_mut().naming = Some(NamePrompt::open(of, window, cx));
    cx.notify();
}

fn submit_name<H: HistoryHost>(view: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let Some(prompt) = view.history_mut().naming.take() else {
        return;
    };
    cx.notify();
    let Some((of, name)) = prompt.submitted(cx) else {
        return;
    };
    match of {
        Naming::Current => {
            let ((connection_id, path), (filter, sort)) = (view.scope(), view.applied());
            let args = QueriesSaveArgs {
                connection_id,
                path,
                name,
                body: FilterBody {
                    r#where: filter,
                    order_by: sort,
                },
                pinned: false,
            };
            let call = client::call(QUERIES_SERVICE_SAVE, (args,), cx);
            written(call.wait(), cx);
        }
        Naming::Saved(entry) => update(&entry, Some(name), None, window, cx),
    }
}

fn recent_row<H: HistoryHost>(
    at: usize,
    entry: &FilterHistoryEntry,
    cx: &mut Context<H>,
) -> AnyElement {
    let entity = cx.entity();
    let (filter, sort) = (entry.r#where.clone(), entry.order_by.clone());
    let none = say(studio::FILTER_HISTORY_NO_FILTER_LABEL, cx);
    let label = summary(filter.as_deref(), sort.as_ref()).unwrap_or_else(|| none.to_string());
    let words = clipped_tip(format!("history-entry-words:{at}"), label.clone());
    list_row("history-entry", label)
        .body(words)
        .focus_key(format!("history-entry:{at}"))
        .on_press(move |window, cx| {
            let (filter, sort) = (filter.clone(), sort.clone());
            entity.update(cx, |view, cx| apply_entry(view, filter, sort, window, cx));
        })
        .into_any_element()
}

/// The button that opens the popover under itself.
pub(crate) fn history_button<H: HistoryHost>(
    id: &'static str,
    history: &History,
    cx: &mut Context<H>,
) -> ActionButton {
    let open = cx.entity();
    let label = say(studio::COMMON_SAVED_AND_RECENT_FILTERS_LABEL, cx);
    tool_button(id, "history", label)
        .bounds_into(history.button.clone())
        .on_press_at(move |drawn, _, cx| {
            open.update(cx, |view, cx| view.open_history(drawn.bottom_left(), cx));
        })
}

/// A filter bar's Clear: the caller sets what a press empties.
pub(crate) fn clear_filters_button(id: &'static str, cx: &App) -> ActionButton {
    action_button(id)
        .icon("clear-all")
        .label(say(common::ACTION_CLEAR_LABEL, cx))
        .variant(ButtonVariant::Toolbar)
        .tooltip(tooltip_card(say(studio::COMMON_CLEAR_FILTERS_TOOLTIP, cx)))
}

pub(crate) fn popover<H: HistoryHost>(view: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let at = view.history().at?;
    let entity = cx.entity();
    let close = entity.clone();
    let mut popover = point_popover("filter-history", at)
        .toggle(view.history().button.clone())
        .on_close(move |_, cx| {
            close.update(cx, |view, cx| {
                // The name prompt joins no layer stack, so a press in it reaches here.
                if view.history().naming.is_none() {
                    close_history(view, cx);
                }
            });
        });
    popover = popover.child(text(say(studio::FILTER_HISTORY_SAVED_TITLE, cx)));
    if view.history().saved.is_empty() {
        let empty = say(studio::PROJECT_MENU_SAVED_FILTERS_EMPTY, cx);
        popover = popover.child(text(empty));
    }
    for (index, entry) in view.history().saved.iter().enumerate() {
        let acts = Acts {
            apply: |view: &mut H, entry, window, cx| apply_saved(view, &entry, window, cx),
            pin: |_, entry, window, cx| {
                update(&entry, None, Some(!entry.pinned), window, cx);
            },
            rename: Some(|view, entry, window, cx| {
                name_prompt(view, Naming::Saved(Box::new(entry)), window, cx);
            }),
            delete: |_, entry, _, cx| written(delete_saved(entry.id, cx), cx),
        };
        popover = popover.child(saved_row("saved-entry", index, entry, acts, None, cx));
    }
    popover = popover.child(text(say(studio::SAVED_LIST_RECENT_LABEL, cx)));
    if view.history().recent.is_empty() {
        let empty = say(studio::FILTER_HISTORY_EMPTY_RECENT_EMPTY, cx);
        popover = popover.child(text(empty));
    }
    for (index, entry) in view.history().recent.iter().enumerate() {
        popover = popover.child(recent_row::<H>(index, entry, cx));
    }
    let save = entity.clone();
    popover = popover.child(
        action_button("save-current-filter")
            .icon("add")
            .label(say(studio::FILTER_HISTORY_SAVE_CURRENT_LABEL, cx))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |window, cx| {
                save.update(cx, |view, cx| {
                    name_prompt(view, Naming::Current, window, cx);
                });
            }),
    );
    if let Some(naming) = &view.history().naming {
        let submit = entity.clone();
        let cancel = entity.clone();
        let prompt = naming
            .draw(
                studio::FILTER_HISTORY_NAME_PROMPT_TITLE,
                studio::FILTER_HISTORY_RENAME_PROMPT_TITLE,
                cx,
            )
            .on_submit(move |window, cx| {
                submit.update(cx, |view, cx| submit_name(view, window, cx))
            })
            .on_close(move |_, cx| {
                cancel.update(cx, |view, cx| {
                    view.history_mut().naming = None;
                    cx.notify();
                });
            });
        popover = popover.child(prompt);
    }
    Some(popover.into_any_element())
}
