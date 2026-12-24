//! Adding, replacing and deleting documents. A write goes to the server at once.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, SharedString, Subscription, Window, div, px};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId, chord};
use kira_core::view::overlays::OverlayRegistry;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::beautify::{self, Mode};
use kira_studio::data::{self, Scope};
use kira_studio::document;
use kira_studio::engine::EngineError;
use kira_studio::view_op::Move;
use kira_ui::controls::{BadgeVariant, ButtonVariant, action_button, badge};
use kira_ui::mark;
use kira_ui::overlay::tooltip_card;
use kira_wire::RowValues;
use kira_wire::model::MutationRowOp;

use crate::celleditor::reason;
use crate::documents::DocumentView;
use crate::view::{detail, on_view, say, say_with};
use crate::{committed, dirty};

const NEW_DOCUMENT: &str = "{\n  \n}";
pub(super) const EDITOR_HEIGHT: f32 = 220.0;

/// The text being written: a new document, or the replacement of a loaded one.
pub(super) struct Draft {
    /// Canonical EJSON; none for a new document.
    pub(super) id: Option<String>,
    editor: Entity<Editor>,
    /// The loaded document in shell text: the guard against a change made elsewhere.
    original: String,
    _changes: Subscription,
}

impl Draft {
    fn changed(&self, cx: &App) -> bool {
        self.editor.read(cx).text(cx).as_ref() != self.original
    }
}

/// Why a write control is off; none when it works.
pub(super) struct Gates {
    pub(super) insert: Option<SharedString>,
    pub(super) delete: Option<SharedString>,
    update: Option<SharedString>,
}

fn row(pairs: &[(&str, &str)]) -> Option<RowValues> {
    Some(RowValues(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Some((*v).to_owned())))
            .collect(),
    ))
}

impl DocumentView {
    pub(super) fn gates(&self, cx: &mut App) -> Gates {
        let stale = self.stale(cx);
        let connections = Connections::shared(cx);
        let connections = connections.read(cx);
        let id = &self.connection_id;
        let read_only = connections.record(id).is_some_and(|r| r.read_only);
        let has = |cap: &str| connections.has_cap(id, cap);
        let (insert, delete, update) = (has("canInsert"), has("canDelete"), has("canUpdate"));
        let off = |capable: bool| {
            let message = if stale {
                studio::COMMON_CONNECTION_LOST_TOOLTIP
            } else if !capable {
                studio::COMMON_WRITE_UNSUPPORTED_TOOLTIP
            } else if read_only {
                studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP
            } else {
                return None;
            };
            Some(say(message, cx))
        };
        let update = if stale {
            Some(say(studio::COMMON_CONNECTION_LOST_TOOLTIP, cx))
        } else if !update {
            Some(say(studio::DOCUMENTS_GATE_NO_UPDATE_TOOLTIP, cx))
        } else if read_only {
            Some(say(studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP, cx))
        } else {
            None
        };
        Gates {
            insert: off(insert),
            delete: off(delete),
            update,
        }
    }

    /// A projected or cut document would lose fields on replacement, so neither is edited.
    pub(super) fn edit_off(&self, gates: &Gates, row: usize, cx: &App) -> Option<SharedString> {
        if let Some(why) = &gates.update {
            return Some(why.clone());
        }
        let doc = self.shown.as_ref()?.docs.get(row)?;
        if doc.truncated {
            let size = kira_i18n::format::bytes(64.0 * 1024.0);
            let args = [("size", Arg::from(size.as_str()))];
            return Some(say_with(studio::DOCUMENTS_GATE_TRUNCATED_TOOLTIP, &args, cx).into());
        }
        self.projection
            .is_some()
            .then(|| say(studio::DOCUMENTS_GATE_PROJECTION_TOOLTIP, cx))
    }

    /// The row being edited.
    pub(super) fn editing_row(&self) -> Option<usize> {
        let id = self.editing.as_ref()?.id.as_deref()?;
        self.shown.as_ref()?.docs.iter().position(|d| d.id == id)
    }

    fn draft(
        &mut self,
        id: Option<String>,
        original: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Draft {
        let options = EditorOptions {
            language: EditorLanguage::Json,
            label: say(studio::COMMON_DOCUMENTS_ARIA, cx),
            readonly: false,
            flush: false,
            soft_wrap: false,
            auto_close: true,
        };
        let editor = Editor::new(options, original.clone(), window, cx);
        editor.update(cx, |editor, cx| editor.focus(window, cx));
        let changes = cx.subscribe(&editor, |view, _, event, cx| {
            if matches!(event, EditorEvent::Changed) {
                view.publish_dirty(cx);
                cx.notify();
            }
        });
        Draft {
            id,
            editor,
            original,
            _changes: changes,
        }
    }

    pub(super) fn publish_dirty(&self, cx: &mut Context<Self>) {
        let changed = [&self.creating, &self.editing]
            .into_iter()
            .flatten()
            .any(|draft| draft.changed(cx));
        dirty::set(&self.tab_id, changed, cx);
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft(None, NEW_DOCUMENT.to_owned(), window, cx);
        self.creating = Some(draft);
        self.publish_dirty(cx);
        cx.notify();
    }

    pub(super) fn start_edit(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let gates = self.gates(cx);
        if self.edit_off(&gates, row, cx).is_some() {
            return;
        }
        let Some(doc) = self.shown.as_ref().and_then(|s| s.docs.get(row)) else {
            return;
        };
        let (id, body) = (doc.id.clone(), document::shell_text(&doc.body));
        if !self.list.is_open(&id) {
            self.list.toggle(&id);
        }
        let draft = self.draft(Some(id), body, window, cx);
        self.editing = Some(draft);
        self.publish_dirty(cx);
        cx.notify();
    }

    pub(super) fn close_draft(&mut self, new: bool, cx: &mut Context<Self>) {
        if new {
            self.creating = None;
        } else {
            self.editing = None;
        }
        self.publish_dirty(cx);
        cx.notify();
    }

    pub(super) fn save_draft(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = if new { &self.creating } else { &self.editing };
        let Some(draft) = draft else {
            return;
        };
        // A second Save before the answer would insert a second document.
        if self.saving {
            return;
        }
        if self.stale(cx) {
            self.action_error = Some(say(studio::COMMON_CONNECTION_LOST_ERROR, cx).to_string());
            cx.notify();
            return;
        }
        let text = draft.editor.read(cx).text(cx).to_string();
        let op = match &draft.id {
            None => MutationRowOp {
                kind: "insert".to_owned(),
                values: row(&[("$document", &text)]),
                ..MutationRowOp::default()
            },
            Some(id) => MutationRowOp {
                kind: "update".to_owned(),
                key: row(&[("_id", id)]),
                changes: row(&[("$document", &text)]),
                expect: row(&[("$document", &draft.original)]),
                ..MutationRowOp::default()
            },
        };
        self.send(op, Some(new), window, cx);
    }

    /// `closes` names the draft a success closes.
    fn send(
        &mut self,
        op: MutationRowOp,
        closes: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = true;
        let reply = data::mutate(
            &self.tab_id,
            &self.connection_id,
            &self.path,
            std::slice::from_ref(&op),
            cx,
        );
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            handle
                .update(cx, |_, window, cx| {
                    this.update(cx, |view, cx| {
                        view.saving = false;
                        match reply {
                            Ok(_) => view.written(closes, cx),
                            Err(error) => view.write_failed(error, op, closes, window, cx),
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn written(&mut self, closes: Option<bool>, cx: &mut Context<Self>) {
        self.action_error = None;
        if let Some(new) = closes {
            self.close_draft(new, cx);
        }
        let dropped = data::invalidate(&self.connection_id, &self.path, Some(Scope::Pages), cx);
        cx.spawn(async move |this, cx| {
            // The cached page would answer the read, so it must be gone first.
            let dropped = dropped.await;
            this.update(cx, |view, cx| match dropped {
                Ok(_) => {
                    view.load(Move::to(view.page_index, view.page_size), cx);
                    committed::announce(&view.connection_id, &view.path, cx);
                }
                Err(error) => view.action_error = Some(error.message),
            })
            .ok();
        })
        .detach();
    }

    fn write_failed(
        &mut self,
        error: EngineError,
        op: MutationRowOp,
        closes: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if error.code != "E_CONFLICT" || !detail(&error, "changed") {
            self.action_error = Some(error.message);
            return;
        }
        let body = say(studio::COMMON_OVERWRITE_CONFIRM_BODY, cx);
        let question = Question {
            title: say(studio::COMMON_OVERWRITE_CONFIRM_TITLE, cx).to_string(),
            message: format!("{} {body}", error.message),
            confirm_label: say(common::ACTION_OVERWRITE_LABEL, cx).to_string(),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
        let op = MutationRowOp { expect: None, ..op };
        self.ask(question, window, cx, move |view, window, cx| {
            view.send(op, closes, window, cx);
        });
    }

    /// Runs `confirmed` when the person agrees; a declined question changes nothing.
    fn ask(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
        confirmed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let handle = window.window_handle();
        let Some(overlays) = OverlayRegistry::of(handle.window_id(), cx) else {
            return;
        };
        let view = cx.entity().downgrade();
        let reply = move |choice: Choice, cx: &mut App| {
            if choice == Choice::Confirm {
                on_view(view, handle, cx, confirmed);
            }
        };
        overlays
            .confirm
            .update(cx, |dialog, cx| dialog.ask(question, reply, cx));
    }

    pub(super) fn delete(&mut self, row_at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.shown.as_ref().and_then(|s| s.docs.get(row_at)) else {
            return;
        };
        let id = doc.id.clone();
        let args = [("id", Arg::from(id.as_str()))];
        let body = say_with(studio::DOCUMENTS_DELETE_CONFIRM_BODY, &args, cx);
        let irreversible = say(common::CONFIRM_IRREVERSIBLE_BODY, cx);
        let question = Question::delete(
            say(studio::DOCUMENTS_DELETE_CONFIRM_TITLE, cx).to_string(),
            format!("{body} {irreversible}"),
            cx,
        );
        self.ask(question, window, cx, move |view, window, cx| {
            let op = MutationRowOp {
                kind: "delete".to_owned(),
                key: row(&[("_id", &id)]),
                ..MutationRowOp::default()
            };
            view.send(op, None, window, cx);
        });
    }

    fn beautify(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = if new { &self.creating } else { &self.editing };
        let Some(editor) = draft.as_ref().map(|d| d.editor.clone()) else {
            return;
        };
        match beautify::shell(&editor.read(cx).text(cx), Mode::Indented) {
            Ok(text) => {
                self.action_error = None;
                editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
                self.publish_dirty(cx);
            }
            Err(why) => self.action_error = Some(reason(&why, cx).to_string()),
        }
        cx.notify();
    }

    fn reset(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = if new { &self.creating } else { &self.editing };
        let Some(draft) = draft else {
            return;
        };
        let (editor, text) = (draft.editor.clone(), draft.original.clone());
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        self.publish_dirty(cx);
        cx.notify();
    }

    /// The editor with its Save and Cancel.
    pub(super) fn editor_panel(&mut self, new: bool, cx: &mut Context<Self>) -> AnyElement {
        let draft = if new { &self.creating } else { &self.editing };
        let Some(editor) = draft.as_ref().map(|d| d.editor.clone()) else {
            return div().into_any_element();
        };
        let prefix = if new { "document-new" } else { "document-edit" };
        let stale = self.stale(cx);
        editor.update(cx, |editor, cx| editor.set_readonly(stale, cx));
        let view = cx.entity();
        let press = |f: fn(&mut Self, bool, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| f(view, new, window, cx));
            }
        };
        let mut save = action_button(format!("{prefix}-save"))
            .label(say(common::ACTION_SAVE_LABEL, cx))
            .variant(ButtonVariant::DialogPrimary)
            .pending(self.saving)
            .disabled(stale)
            .on_press(press(Self::save_draft));
        save = if stale {
            save.tooltip(tooltip_card(say(
                studio::COMMON_CONNECTION_LOST_TOOLTIP,
                cx,
            )))
        } else {
            save.tooltip(
                tooltip_card(say(common::ACTION_SAVE_LABEL, cx))
                    .shortcut(chord(ShortcutId::FormSave, cx)),
            )
        };
        let changed = draft.as_ref().is_some_and(|d| d.changed(cx));
        let revert = if changed {
            studio::EDIT_BUFFER_REVERT_TOOLTIP
        } else {
            studio::EDIT_BUFFER_REVERTED_TOOLTIP
        };
        let bytes = kira_i18n::format::bytes(editor.read(cx).text(cx).len() as f64);
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .children(changed.then(|| {
                badge(format!("{prefix}-modified"))
                    .label(say(studio::EDIT_BUFFER_MODIFIED_STATUS, cx))
                    .variant(BadgeVariant::Warn)
            }))
            .child(badge(format!("{prefix}-byte-badge")).label(bytes))
            .child(
                action_button(format!("{prefix}-beautify-indented"))
                    .icon("expand-all")
                    .name(say(studio::API_COMMON_BEAUTIFY_LABEL, cx))
                    .variant(ButtonVariant::Toolbar)
                    .tooltip(tooltip_card(say(studio::EDIT_BUFFER_BEAUTIFY_TOOLTIP, cx)))
                    .disabled(stale)
                    .on_press(press(Self::beautify)),
            )
            .child(
                action_button(format!("{prefix}-beautify-reset"))
                    .icon("discard")
                    .name(say(common::REVERT_LABEL, cx))
                    .variant(ButtonVariant::Toolbar)
                    .tooltip(tooltip_card(say(revert, cx)))
                    .disabled(!changed || stale)
                    .on_press(press(Self::reset)),
            )
            .child(div().flex_1())
            .child(save)
            .child(
                action_button(format!("{prefix}-cancel"))
                    .label(say(common::ACTION_CANCEL_LABEL, cx))
                    .variant(ButtonVariant::Dialog)
                    .on_press(press(|view, new, _, cx| view.close_draft(new, cx))),
            );
        div()
            .key_context(KeyScope::Form.key_context().unwrap_or_default())
            .flex()
            .flex_col()
            .h(px(EDITOR_HEIGHT))
            .child(div().flex_1().min_h_0().child(editor))
            .child(actions)
            .into_any_element()
    }

    pub(super) fn new_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.creating.as_ref()?;
        let panel = self.editor_panel(true, cx);
        Some(mark("document-new", div().flex_none().child(panel)).into_any_element())
    }

    pub(super) fn on_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(window, cx);
    }
}
