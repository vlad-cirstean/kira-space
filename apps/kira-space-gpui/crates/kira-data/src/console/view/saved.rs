//! The saved queries popover: apply, pin, rename or delete one, or save the document under a name.

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, IntoElement, ParentElement as _, Pixels,
    Styled as _, Window, div, point, px,
};
use kira_core::view::tree_panel::row_height;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::list::{ListHandle, ListRow, RowCtx, virtual_list};
use kira_ui::overlay::point_popover;
use kira_ui::scale::{SAVED_MENU_X, SAVED_MENU_Y};
use kira_ui::{mark, text};
use kira_wire::bridge::{
    QUERIES_SERVICE_LIST_CONSOLE, QUERIES_SERVICE_SAVE_CONSOLE, QueriesListArgs,
    QueriesSaveConsoleArgs,
};
use kira_wire::model::{ConsoleBody, SavedQuery};
use std::cell::Cell;
use std::rc::Rc;

use super::ConsoleView;
use super::schema::{Held, hold};
use crate::paged::RowStop;
use crate::saved_row::{
    Acts, Guarded, NamePrompt, Naming, delete_saved, saved_row, touch_saved, update_saved,
};
use crate::view::say;

#[derive(Default)]
pub(crate) struct Saved {
    open: bool,
    /// The live box of the button that toggles the popover.
    pub(super) button: Rc<Cell<Bounds<Pixels>>>,
    /// Held once first opened, so reopening reads nothing and a push renews it.
    list: Held<Vec<SavedQuery>>,
    naming: Option<NamePrompt>,
    /// The focus the prompt took, for the popover to hear Escape again.
    back: Option<FocusHandle>,
    /// The overwrite question is open.
    asking: bool,
    error: Option<String>,
    /// The entry list's roving stop.
    rows: ListHandle,
}

/// Entries drawn before the list scrolls.
const SHOWN: usize = 12;

fn entry_acts() -> Acts<ConsoleView> {
    Acts {
        apply: |view, entry, window, cx| view.apply_saved(&entry, window, cx),
        pin: |view, entry, window, cx| {
            let next = Some(!entry.pinned);
            view.update_saved(entry, None, next, window, cx);
        },
        rename: Some(|view, entry, window, cx| {
            view.name_prompt(Naming::Saved(Box::new(entry)), window, cx);
        }),
        delete: |view, entry, _, cx| {
            view.written(delete_saved(entry.id, cx), cx);
        },
    }
}

/// Every console's list, not only this one's.
fn renew(cx: &App) {
    client::invalidate(&Prefix::method(QUERIES_SERVICE_LIST_CONSOLE), cx);
}

impl ConsoleView {
    pub(super) fn toggle_saved(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.saved.open {
            return self.close_saved(cx);
        }
        self.saved.open = true;
        self.saved.error = None;
        if self.saved.list.is_none() {
            let args = QueriesListArgs {
                connection_id: self.connection_id.clone(),
                path: self.path.clone(),
            };
            let key = Key::new(QUERIES_SERVICE_LIST_CONSOLE, &(args,));
            self.saved.list = hold(key, cx);
        }
        cx.notify();
    }

    fn close_saved(&mut self, cx: &mut Context<Self>) {
        self.saved.open = false;
        self.saved.naming = None;
        cx.notify();
    }

    fn saved_failed(&mut self, error: impl std::fmt::Display, cx: &mut Context<Self>) {
        self.saved.error = Some(error.to_string());
        cx.notify();
    }

    /// A write landed: the list is read again and an older failure no longer holds.
    fn saved_ok(&mut self, cx: &mut Context<Self>) {
        self.saved.error = None;
        renew(cx);
        cx.notify();
    }

    /// Runs a write of the list, then reads it again.
    fn written<R: 'static>(
        &mut self,
        write: impl std::future::Future<Output = Result<R, CallError>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let reply = write.await;
            this.update(cx, |view, cx| match reply {
                Ok(_) => view.saved_ok(cx),
                Err(error) => view.saved_failed(error_text(&error), cx),
            })
            .ok();
        })
        .detach();
    }

    /// A write of `entry` as it was shown. One another window changed asks before overwriting.
    fn update_saved(
        &mut self,
        entry: SavedQuery,
        name: Option<String>,
        pinned: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        update_saved(&entry, name, pinned, window, cx, |view, outcome, cx| {
            view.saved.asking = matches!(outcome, Guarded::Asking);
            match outcome {
                Guarded::Asking => {}
                Guarded::Written => view.saved_ok(cx),
                Guarded::Declined => renew(cx),
                Guarded::Failed(error) => view.saved_failed(error, cx),
            }
        });
    }

    /// Replaces the document as one edit, so undo brings the typed text back.
    fn apply_saved(&mut self, entry: &SavedQuery, window: &mut Window, cx: &mut Context<Self>) {
        let body: ConsoleBody = match serde_json::from_value(entry.body.clone()) {
            Ok(body) => body,
            Err(error) => return self.saved_failed(error, cx),
        };
        touch_saved(entry.id.clone(), cx);
        self.close_saved(cx);
        self.editor.update(cx, |editor, cx| {
            // Selecting first would have undo bring the selection back with the text.
            editor.set_text(body.text.clone(), window, cx);
            let end = body.text.len();
            editor.set_selection(end..end, cx);
            editor.focus(window, cx);
        });
        // `set_text` raises no change event.
        self.edited(cx);
    }

    fn name_prompt(&mut self, of: Naming, window: &mut Window, cx: &mut Context<Self>) {
        self.saved.back = window.focused(cx);
        self.saved.naming = Some(NamePrompt::open(of, window, cx));
        cx.notify();
    }

    fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(back) = self.saved.back.take() {
            window.focus(&back, cx);
        }
    }

    fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.saved.naming.take() else {
            return;
        };
        self.refocus(window, cx);
        cx.notify();
        let Some((of, name)) = prompt.submitted(cx) else {
            return;
        };
        match of {
            Naming::Saved(entry) => self.update_saved(*entry, Some(name), None, window, cx),
            Naming::Current => {
                let args = QueriesSaveConsoleArgs {
                    connection_id: self.connection_id.clone(),
                    path: self.path.clone(),
                    name,
                    body: ConsoleBody {
                        text: self.typed(cx).to_string(),
                    },
                    pinned: false,
                };
                let call = client::call(QUERIES_SERVICE_SAVE_CONSOLE, (args,), cx);
                self.written(call.wait(), cx);
            }
        }
    }

    /// The entries as a keyboard list: arrows and type-ahead move, Enter applies.
    fn saved_list(&self, entries: Vec<SavedQuery>, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<ListRow> = entries
            .iter()
            .map(|e| ListRow::new(e.id.clone(), "console-saved-entry").label(e.name.clone()))
            .collect();
        let height = row_height(cx) * rows.len().min(SHOWN) as f32;
        let (view, list) = (cx.entity(), self.saved.rows.clone());
        let entries = Rc::new(entries);
        let render = {
            let (view, entries) = (view.clone(), entries.clone());
            move |row: RowCtx, _: &mut Window, cx: &mut App| {
                let entry = &entries[row.index];
                let stop = RowStop::of(&list, &entry.id, row, cx);
                view.update(cx, |_, cx| {
                    let acts = entry_acts();
                    saved_row(
                        "console-saved-entry",
                        row.index,
                        entry,
                        acts,
                        Some(stop),
                        cx,
                    )
                })
            }
        };
        let open = move |index: usize, window: &mut Window, cx: &mut App| {
            if let Some(entry) = entries.get(index).cloned() {
                view.update(cx, |view, cx| view.apply_saved(&entry, window, cx));
            }
        };
        let list = virtual_list("console-saved-rows", rows, row_height(cx), render)
            .handle(&self.saved.rows)
            .on_open(open);
        div().h(height).child(list).into_any_element()
    }

    /// The popover, then the name prompt over the whole view.
    pub(super) fn saved_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.saved.open {
            return Vec::new();
        }
        let view = cx.entity();
        let close = view.clone();
        let mut popover = point_popover(
            "console-saved-menu",
            point(px(SAVED_MENU_X), px(SAVED_MENU_Y)),
        )
        .toggle(self.saved.button.clone())
        .on_close(move |_, cx| {
            close.update(cx, |view, cx| {
                // A click in the name prompt or the question is outside the popover.
                if view.saved.naming.is_none() && !view.saved.asking {
                    view.close_saved(cx);
                }
            });
        });
        let (entries, failed) = match &self.saved.list {
            Some((query, _)) => {
                let state = query.state(cx);
                (state.data.cloned(), state.error.map(error_text))
            }
            None => (None, None),
        };
        if let Some(error) = self.saved.error.clone().or(failed) {
            popover = popover.child(mark("console-saved-error", div().child(text(error))));
        }
        if let Some(entries) = &entries {
            if entries.is_empty() {
                popover = popover.child(text(say(studio::CONSOLE_SAVED_MENU_EMPTY, cx)));
            }
            if !entries.is_empty() {
                popover = popover.child(self.saved_list(entries.clone(), cx));
            }
        }
        let save = view.clone();
        popover = popover.child(
            action_button("console-save-current")
                .icon("add")
                .label(say(studio::CONSOLE_SAVED_MENU_SAVE_CURRENT_LABEL, cx))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| {
                    save.update(cx, |view, cx| view.name_prompt(Naming::Current, window, cx));
                }),
        );
        let prompt = self.saved.naming.as_ref().map(|naming| {
            let submit = view.clone();
            let cancel = view.clone();
            naming
                .draw(
                    studio::CONSOLE_SAVED_MENU_NAME_TITLE_TITLE,
                    studio::CONSOLE_SAVED_MENU_RENAME_TITLE_TITLE,
                    cx,
                )
                .on_submit(move |window, cx| {
                    submit.update(cx, |view, cx| view.named(window, cx));
                })
                .on_close(move |window, cx| {
                    cancel.update(cx, |view, cx| {
                        view.saved.naming = None;
                        view.refocus(window, cx);
                        cx.notify();
                    });
                })
        });
        let mut shown = vec![popover.into_any_element()];
        shown.extend(prompt.map(IntoElement::into_any_element));
        shown
    }
}
