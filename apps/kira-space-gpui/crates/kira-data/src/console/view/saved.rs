//! The saved queries popover: apply one, or save the document under a name.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Window, div, point, px,
};
use gpui_component::input::InputState;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::{point_popover, text_prompt};
use kira_ui::{mark, text};
use kira_wire::bridge::{
    QUERIES_SERVICE_LIST_CONSOLE, QUERIES_SERVICE_SAVE_CONSOLE, QUERIES_SERVICE_TOUCH,
    QueriesIdArgs, QueriesListArgs, QueriesSaveConsoleArgs,
};
use kira_wire::model::{ConsoleBody, SavedQuery};
use serde_json::json;

use super::ConsoleView;
use crate::view::say;

#[derive(Default)]
pub(crate) struct Saved {
    open: bool,
    entries: Vec<SavedQuery>,
    naming: Option<Entity<InputState>>,
    error: Option<String>,
}

impl ConsoleView {
    pub(super) fn toggle_saved(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.saved.open {
            return self.close_saved(cx);
        }
        self.saved.open = true;
        self.load_saved(cx);
        cx.notify();
    }

    fn close_saved(&mut self, cx: &mut Context<Self>) {
        self.saved.open = false;
        self.saved.naming = None;
        cx.notify();
    }

    fn load_saved(&mut self, cx: &mut Context<Self>) {
        let args = QueriesListArgs {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
        };
        let call = client::call(QUERIES_SERVICE_LIST_CONSOLE, (args,), cx);
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| {
                match reply {
                    Ok(entries) => view.saved.entries = entries,
                    Err(error) => view.saved.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Replaces the document as one edit, so undo brings the typed text back.
    fn apply_saved(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.saved.entries.get(at) else {
            return;
        };
        let body: ConsoleBody = match serde_json::from_value(entry.body.clone()) {
            Ok(body) => body,
            Err(error) => {
                self.saved.error = Some(error.to_string());
                return cx.notify();
            }
        };
        let args = QueriesIdArgs {
            id: entry.id.clone(),
        };
        // Only the menu's order rides on it.
        let call = client::call(QUERIES_SERVICE_TOUCH, (args,), cx);
        cx.spawn(async move |_, _| call.wait().await.ok()).detach();
        self.close_saved(cx);
        self.editor.update(cx, |editor, cx| {
            let all = 0..editor.text(cx).len();
            editor.set_selection(all, cx);
            editor.insert_text(&body.text, window, cx);
            editor.focus(window, cx);
        });
        let typed = body.text;
        self.patch(json!({ "text": typed }), cx);
    }

    fn name_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| input.focus(window, cx));
        self.saved.naming = Some(input);
        cx.notify();
    }

    fn save_current(&mut self, name: String, cx: &mut Context<Self>) {
        self.saved.naming = None;
        if name.is_empty() {
            return cx.notify();
        }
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
        cx.spawn(async move |this, cx| {
            let reply = call.wait().await;
            this.update(cx, |view, cx| match reply {
                Ok(_) => view.load_saved(cx),
                Err(error) => {
                    view.saved.error = Some(error.to_string());
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn saved_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.saved.open {
            return None;
        }
        let view = cx.entity();
        let close = view.clone();
        let mut popover = point_popover("console-saved-menu", point(px(160.0), px(80.0)))
            .on_close(move |_, cx| close.update(cx, |view, cx| view.close_saved(cx)));
        if let Some(error) = &self.saved.error {
            popover = popover.child(text(error.clone()));
        }
        if self.saved.entries.is_empty() {
            popover = popover.child(text(say(studio::CONSOLE_SAVED_MENU_EMPTY, cx)));
        }
        for (at, entry) in self.saved.entries.iter().enumerate() {
            let apply = view.clone();
            let row = div()
                .id(("console-saved", at))
                .child(text(entry.name.clone()))
                .on_click(move |_, window, cx| {
                    apply.update(cx, |view, cx| view.apply_saved(at, window, cx));
                });
            popover = popover.child(mark("console-saved-entry", row));
        }
        let save = view.clone();
        popover = popover.child(
            action_button("console-save-current")
                .icon("add")
                .label(say(studio::CONSOLE_SAVED_MENU_SAVE_CURRENT_LABEL, cx))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| {
                    save.update(cx, |view, cx| view.name_prompt(window, cx));
                }),
        );
        if let Some(input) = &self.saved.naming {
            let submit = view.clone();
            let cancel = view.clone();
            let value = input.clone();
            popover = popover.child(
                text_prompt(
                    say(studio::CONSOLE_SAVED_MENU_NAME_TITLE_TITLE, cx),
                    input,
                    say(common::ACTION_CANCEL_LABEL, cx),
                    say(common::ACTION_SAVE_LABEL, cx),
                    say(common::ACTION_CLOSE_LABEL, cx),
                )
                .on_submit(move |_, cx| {
                    let name = value.read(cx).value().trim().to_string();
                    submit.update(cx, |view, cx| view.save_current(name, cx));
                })
                .on_close(move |_, cx| {
                    cancel.update(cx, |view, cx| {
                        view.saved.naming = None;
                        cx.notify();
                    });
                }),
            );
        }
        Some(popover.into_any_element())
    }
}
