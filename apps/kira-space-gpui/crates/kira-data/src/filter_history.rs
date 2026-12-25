//! The filter history popover of a data view: saved filters (pin, rename, delete) over the recent
//! ones.

use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Window, div,
};
use gpui_component::input::InputState;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::point_popover;
use kira_ui::{mark, text};
use kira_wire::bridge::{
    QUERIES_SERVICE_DELETE, QUERIES_SERVICE_HISTORY_LIST, QUERIES_SERVICE_HISTORY_RECORD,
    QUERIES_SERVICE_LIST, QUERIES_SERVICE_SAVE, QUERIES_SERVICE_TOUCH, QueriesHistoryListArgs,
    QueriesHistoryRecordArgs, QueriesIdArgs, QueriesListArgs, QueriesSaveArgs,
};
use kira_wire::model::{FilterBody, FilterHistoryEntry, SavedQuery, SortSpec};

use crate::saved_row::{Acts, Guarded, saved_row, update_saved};
use crate::view::{save_prompt, say};

/// What the name prompt is for.
enum Naming {
    Current,
    Saved(Box<SavedQuery>),
}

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
    naming: Option<(Naming, Entity<InputState>)>,
    /// The overwrite question is open, so a press in it is not one outside the popover.
    asking: bool,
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
                    view.history_failed(error.to_string());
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
    let args = QueriesIdArgs {
        id: entry.id.clone(),
    };
    let call = client::call(QUERIES_SERVICE_TOUCH, (args,), cx);
    // The use time only orders the list.
    cx.spawn(async move |_, _| call.wait().await.ok()).detach();
    apply_entry(view, body.r#where, body.order_by, window, cx);
}

/// Runs a saved-list write, then reads the lists again.
fn written<H: HistoryHost, R: 'static, E: std::fmt::Display + 'static>(
    reply: impl Future<Output = Result<R, E>> + 'static,
    cx: &mut Context<H>,
) {
    cx.spawn(async move |this, cx| {
        let reply = reply.await;
        this.update(cx, |view, cx| {
            if let Err(error) = reply {
                view.history_failed(error.to_string());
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
        view.history_mut().asking = matches!(outcome, Guarded::Asking);
        match outcome {
            Guarded::Asking => return,
            Guarded::Written | Guarded::Declined => {}
            Guarded::Failed(error) => view.history_failed(error),
        }
        load(view, cx);
    });
}

fn delete_saved<H: HistoryHost>(id: String, cx: &mut Context<H>) {
    let call = client::call(QUERIES_SERVICE_DELETE, (QueriesIdArgs { id },), cx);
    written(call.wait(), cx);
}

fn name_prompt<H: HistoryHost>(
    view: &mut H,
    what: Naming,
    value: String,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
    view.history_mut().naming = Some((what, input));
    cx.notify();
}

fn submit_name<H: HistoryHost>(view: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let Some((what, input)) = view.history_mut().naming.take() else {
        return;
    };
    let name = input.read(cx).value().trim().to_owned();
    cx.notify();
    if name.is_empty() {
        return;
    }
    match what {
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
    let row = div().id(("history-entry", at)).child(text(label)).on_click(
        move |_: &ClickEvent, window, cx| {
            let (filter, sort) = (filter.clone(), sort.clone());
            entity.update(cx, |view, cx| apply_entry(view, filter, sort, window, cx));
        },
    );
    mark("history-entry", row).into_any_element()
}

pub(crate) fn popover<H: HistoryHost>(view: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let at = view.history().at?;
    let entity = cx.entity();
    let close = entity.clone();
    let mut popover = point_popover("filter-history", at).on_close(move |_, cx| {
        close.update(cx, |view, cx| {
            if !view.history().asking {
                close_history(view, cx);
            }
        })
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
                let name = entry.name.clone();
                name_prompt(view, Naming::Saved(Box::new(entry)), name, window, cx);
            }),
            delete: |_, entry, _, cx| delete_saved(entry.id, cx),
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
                    name_prompt(view, Naming::Current, String::new(), window, cx);
                });
            }),
    );
    if let Some((what, input)) = &view.history().naming {
        let title = match what {
            Naming::Current => studio::FILTER_HISTORY_NAME_PROMPT_TITLE,
            Naming::Saved(_) => studio::FILTER_HISTORY_RENAME_PROMPT_TITLE,
        };
        let submit = entity.clone();
        let cancel = entity.clone();
        let prompt = save_prompt(title, input, cx)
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
