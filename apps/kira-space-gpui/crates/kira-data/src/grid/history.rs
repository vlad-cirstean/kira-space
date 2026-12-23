//! The filter history popover: saved filters (pin, rename, delete) over the recent ones.

use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_component::input::InputState;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::{point_popover, text_prompt};
use kira_ui::{mark, text};
use kira_wire::bridge::{
    QUERIES_SERVICE_DELETE, QUERIES_SERVICE_HISTORY_LIST, QUERIES_SERVICE_HISTORY_RECORD,
    QUERIES_SERVICE_LIST, QUERIES_SERVICE_SAVE, QUERIES_SERVICE_TOUCH, QUERIES_SERVICE_UPDATE,
    QueriesHistoryListArgs, QueriesHistoryRecordArgs, QueriesIdArgs, QueriesListArgs,
    QueriesSaveArgs, QueriesUpdateArgs,
};
use kira_wire::model::{FilterBody, FilterHistoryEntry, SavedQuery, SortSpec};

use super::DataView;
use crate::view::say;

/// What the name prompt is for.
enum Naming {
    Current,
    Saved(String),
}

#[derive(Default)]
pub(crate) struct History {
    at: Option<Point<Pixels>>,
    saved: Vec<SavedQuery>,
    recent: Vec<FilterHistoryEntry>,
    naming: Option<(Naming, Entity<InputState>)>,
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

impl DataView {
    /// Keeps the applied query in the recent list; the server drops an empty one.
    pub(super) fn record_history(&self, cx: &mut Context<Self>) {
        let args = QueriesHistoryRecordArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            r#where: self.filter.clone(),
            order_by: self.sort.clone(),
        };
        let call = client::call(QUERIES_SERVICE_HISTORY_RECORD, (args,), cx);
        // A lost history entry is not worth a message over the grid.
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
    }

    pub(super) fn open_history(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.history.at = Some(at);
        self.load_history(cx);
    }

    fn load_history(&mut self, cx: &mut Context<Self>) {
        let saved = QueriesListArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
        };
        let recent = QueriesHistoryListArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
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
                        view.history.saved = saved;
                        view.history.recent = recent;
                    }
                    (Err(error), _) | (_, Err(error)) => {
                        view.edit.error = Some(error.to_string());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_history(&mut self, cx: &mut Context<Self>) {
        self.history.at = None;
        self.history.naming = None;
        cx.notify();
    }

    fn apply_entry(
        &mut self,
        filter: Option<String>,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_history(cx);
        self.set_query(filter, sort, window, cx);
        self.revert_query(window, cx);
    }

    fn apply_saved(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.history.saved.get(at) else {
            return;
        };
        let body: FilterBody = match serde_json::from_value(entry.body.clone()) {
            Ok(body) => body,
            Err(error) => {
                self.edit.error = Some(error.to_string());
                return;
            }
        };
        let args = QueriesIdArgs {
            id: entry.id.clone(),
        };
        let call = client::call(QUERIES_SERVICE_TOUCH, (args,), cx);
        // The use time only orders the list.
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
        self.apply_entry(body.r#where, body.order_by, window, cx);
    }

    /// Runs a saved-list write, then reads the lists again.
    fn written<R: 'static, E: std::fmt::Display + 'static>(
        &mut self,
        reply: impl Future<Output = Result<R, E>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| {
                if let Err(error) = reply {
                    view.edit.error = Some(error.to_string());
                }
                view.load_history(cx);
            })
            .ok();
        })
        .detach();
    }

    fn pin(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.history.saved.get(at) else {
            return;
        };
        let args = QueriesUpdateArgs {
            id: entry.id.clone(),
            pinned: Some(!entry.pinned),
            ..QueriesUpdateArgs::default()
        };
        let call = client::call(QUERIES_SERVICE_UPDATE, (args,), cx);
        self.written(call.wait(), cx);
    }

    fn delete_saved(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.history.saved.get(at) else {
            return;
        };
        let args = QueriesIdArgs {
            id: entry.id.clone(),
        };
        let call = client::call(QUERIES_SERVICE_DELETE, (args,), cx);
        self.written(call.wait(), cx);
    }

    fn name_prompt(
        &mut self,
        what: Naming,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        self.history.naming = Some((what, input));
        cx.notify();
    }

    fn submit_name(&mut self, cx: &mut Context<Self>) {
        let Some((what, input)) = self.history.naming.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        cx.notify();
        if name.is_empty() {
            return;
        }
        match what {
            Naming::Current => {
                let args = QueriesSaveArgs {
                    connection_id: self.connection_id.clone(),
                    path: self.path.clone(),
                    name,
                    body: FilterBody {
                        r#where: self.filter.clone(),
                        order_by: self.sort.clone(),
                    },
                    pinned: false,
                };
                let call = client::call(QUERIES_SERVICE_SAVE, (args,), cx);
                self.written(call.wait(), cx);
            }
            Naming::Saved(id) => {
                let args = QueriesUpdateArgs {
                    id,
                    name: Some(name),
                    ..QueriesUpdateArgs::default()
                };
                let call = client::call(QUERIES_SERVICE_UPDATE, (args,), cx);
                self.written(call.wait(), cx);
            }
        }
    }

    fn saved_row(&self, at: usize, entry: &SavedQuery, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let pin = view.clone();
        let rename = view.clone();
        let delete = view.clone();
        let (id, name) = (entry.id.clone(), entry.name.clone());
        let label = div()
            .id(("saved-entry", at))
            .flex_1()
            .child(text(entry.name.clone()))
            .on_click(move |_: &ClickEvent, window, cx| {
                view.update(cx, |view, cx| view.apply_saved(at, window, cx));
            });
        let row = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                action_button(format!("saved-entry-pin-{at}"))
                    .icon(if entry.pinned {
                        "star-full"
                    } else {
                        "star-empty"
                    })
                    .variant(ButtonVariant::Toolbar)
                    .on_press(move |_, cx| pin.update(cx, |view, cx| view.pin(at, cx))),
            )
            .child(label)
            .child(
                action_button(format!("saved-entry-rename-{at}"))
                    .icon("edit")
                    .variant(ButtonVariant::Toolbar)
                    .on_press(move |window, cx| {
                        let (id, name) = (id.clone(), name.clone());
                        rename.update(cx, |view, cx| {
                            view.name_prompt(Naming::Saved(id), name, window, cx);
                        });
                    }),
            )
            .child(
                action_button(format!("saved-entry-delete-{at}"))
                    .icon("trash")
                    .variant(ButtonVariant::Toolbar)
                    .on_press(move |_, cx| {
                        delete.update(cx, |view, cx| view.delete_saved(at, cx));
                    }),
            );
        mark("saved-entry", row).into_any_element()
    }

    fn recent_row(
        &self,
        at: usize,
        entry: &FilterHistoryEntry,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let (filter, sort) = (entry.r#where.clone(), entry.order_by.clone());
        let none = say(studio::FILTER_HISTORY_NO_FILTER_LABEL, cx);
        let label = summary(filter.as_deref(), sort.as_ref()).unwrap_or_else(|| none.to_string());
        let row = div().id(("history-entry", at)).child(text(label)).on_click(
            move |_: &ClickEvent, window, cx| {
                let (filter, sort) = (filter.clone(), sort.clone());
                view.update(cx, |view, cx| view.apply_entry(filter, sort, window, cx));
            },
        );
        mark("history-entry", row).into_any_element()
    }

    pub(super) fn history_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.history.at?;
        let view = cx.entity();
        let close = view.clone();
        let mut popover = point_popover("filter-history", at)
            .on_close(move |_, cx| close.update(cx, |view, cx| view.close_history(cx)));
        popover = popover.child(text(say(studio::FILTER_HISTORY_SAVED_TITLE, cx)));
        if self.history.saved.is_empty() {
            let empty = say(studio::PROJECT_MENU_SAVED_FILTERS_EMPTY, cx);
            popover = popover.child(text(empty));
        }
        for (index, entry) in self.history.saved.iter().enumerate() {
            popover = popover.child(self.saved_row(index, entry, cx));
        }
        popover = popover.child(text(say(studio::SAVED_LIST_RECENT_LABEL, cx)));
        if self.history.recent.is_empty() {
            let empty = say(studio::FILTER_HISTORY_EMPTY_RECENT_EMPTY, cx);
            popover = popover.child(text(empty));
        }
        for (index, entry) in self.history.recent.iter().enumerate() {
            popover = popover.child(self.recent_row(index, entry, cx));
        }
        let save = view.clone();
        popover = popover.child(
            action_button("save-current-filter")
                .icon("add")
                .label(say(studio::FILTER_HISTORY_SAVE_CURRENT_LABEL, cx))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| {
                    save.update(cx, |view, cx| {
                        view.name_prompt(Naming::Current, String::new(), window, cx);
                    });
                }),
        );
        if let Some((what, input)) = &self.history.naming {
            let title = match what {
                Naming::Current => studio::FILTER_HISTORY_NAME_PROMPT_TITLE,
                Naming::Saved(_) => studio::FILTER_HISTORY_RENAME_PROMPT_TITLE,
            };
            let submit = view.clone();
            let cancel = view.clone();
            let prompt = text_prompt(
                say(title, cx),
                input,
                say(common::ACTION_CANCEL_LABEL, cx),
                say(common::ACTION_SAVE_LABEL, cx),
                say(common::ACTION_CLOSE_LABEL, cx),
            )
            .on_submit(move |_, cx| submit.update(cx, |view, cx| view.submit_name(cx)))
            .on_close(move |_, cx| {
                cancel.update(cx, |view, cx| {
                    view.history.naming = None;
                    cx.notify();
                });
            });
            popover = popover.child(prompt);
        }
        Some(popover.into_any_element())
    }
}
