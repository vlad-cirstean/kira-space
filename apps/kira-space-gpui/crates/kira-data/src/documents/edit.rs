//! Adding, replacing and deleting documents. A write goes to the server at once.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EntityId, SharedString, Subscription, Window, div, px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::answer::answered_in;
use kira_core::dialogs::confirm::Question;
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId, chord};
use kira_core::view::confirm::ask_view;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify::{self, Mode};
use kira_studio::data::{self, Scope};
use kira_studio::document;
use kira_studio::engine::EngineError;
use kira_studio::view_op::Move;
use kira_ui::Space;
use kira_ui::controls::{BadgeVariant, ButtonVariant, action_button, badge};
use kira_ui::mark;
use kira_ui::overlay::tooltip_card;
use kira_ui::style::KiraStyle as _;
use kira_ui::{column, row};
use kira_wire::model::MutationRowOp;

use crate::celleditor::reason;
use crate::documents::DocumentView;
use crate::paged::PageHost as _;
use crate::view::{self, detail, row_values, say, say_with};
use crate::{committed, dirty};

const NEW_DOCUMENT: &str = "{\n  \n}";
pub(super) const EDITOR_HEIGHT: f32 = kira_ui::scale::DOCUMENT_BODY_H;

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

impl DocumentView {
    pub(super) fn gates(&self, cx: &mut App) -> Gates {
        let stale = self.stale(cx);
        let id = self.connection_id.clone();
        let mut off = |cap: &str| view::write_gate(&id, cap, stale, cx);
        let (insert, delete, update) = (off("canInsert"), off("canDelete"), off("canUpdate"));
        let unsupported = say(studio::COMMON_WRITE_UNSUPPORTED_TOOLTIP, cx);
        let no_update = say(studio::DOCUMENTS_GATE_NO_UPDATE_TOOLTIP, cx);
        Gates {
            insert,
            delete,
            update: update.map(|why| if why == unsupported { no_update } else { why }),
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
            auto_close: true,
            ..EditorOptions::default()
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

    fn open_draft(&self, new: bool) -> Option<&Draft> {
        if new {
            self.creating.as_ref()
        } else {
            self.editing.as_ref()
        }
    }

    pub(super) fn save_draft(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.open_draft(new) else {
            return;
        };
        // A second Save before the answer would insert a second document.
        if self.saving.pending() {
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
                values: Some(row_values(&[("$document", &text)])),
                ..MutationRowOp::default()
            },
            Some(id) => MutationRowOp {
                kind: "update".to_owned(),
                key: Some(row_values(&[("_id", id)])),
                changes: Some(row_values(&[("$document", &text)])),
                expect: Some(row_values(&[("$document", &draft.original)])),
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
        let (tab_id, at) = (self.tab_id.clone(), self.connection_id.clone());
        let (target, sent) = (self.path.clone(), op.clone());
        let send = move |cx: &mut Context<Self>| {
            data::mutate(&tab_id, &at, &target, std::slice::from_ref(&sent), cx)
        };
        let answered = move |view: &mut Self,
                             reply: Result<i64, EngineError>,
                             window: &mut Window,
                             cx: &mut Context<Self>| match reply {
            Ok(_) => view.written(closes, cx),
            Err(error) => view.write_failed(error, op, closes, window, cx),
        };
        let (connection_id, path) = (self.connection_id.clone(), self.path.clone());
        let gone = move |by: EntityId, cx: &mut App| {
            let target = path.clone();
            committed::announce_dropped(by, connection_id, &path, Some(Scope::Pages), target, cx);
        };
        // Only a save holds the button: each confirmed delete goes out on its own.
        if closes.is_none() {
            let reply = view::outliving(send(cx), cx, gone);
            answered_in(reply, window, cx, move |view, reply, window, cx| {
                // `Err` only when the app is on its way out.
                if let Ok(reply) = reply {
                    answered(view, reply, window, cx);
                }
            })
            .detach();
            return;
        }
        let saving: fn(&mut Self) -> &mut AsyncAction = |view| &mut view.saving;
        view::write_in(&mut self.saving, saving, send, gone, window, cx, answered);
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
        let question = Question::danger(
            say(studio::COMMON_OVERWRITE_CONFIRM_TITLE, cx).to_string(),
            format!("{} {body}", error.message),
            say(common::ACTION_OVERWRITE_LABEL, cx).to_string(),
        );
        let op = MutationRowOp { expect: None, ..op };
        ask_view(question, window, cx, move |view, window, cx| {
            view.send(op, closes, window, cx);
        });
    }

    /// Runs `confirmed` when the person agrees; a declined question changes nothing.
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
        ask_view(question, window, cx, move |view, window, cx| {
            let op = MutationRowOp {
                kind: "delete".to_owned(),
                key: Some(row_values(&[("_id", &id)])),
                ..MutationRowOp::default()
            };
            view.send(op, None, window, cx);
        });
    }

    fn beautify(&mut self, new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.open_draft(new).map(|d| d.editor.clone()) else {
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
        let Some(draft) = self.open_draft(new) else {
            return;
        };
        let (editor, text) = (draft.editor.clone(), draft.original.clone());
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        self.publish_dirty(cx);
        cx.notify();
    }

    /// The editor with its Save and Cancel.
    pub(super) fn editor_panel(&mut self, new: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.open_draft(new).map(|d| d.editor.clone()) else {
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
            .pending(self.saving.pending())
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
        let changed = self.open_draft(new).is_some_and(|d| d.changed(cx));
        let revert = if changed {
            studio::EDIT_BUFFER_REVERT_TOOLTIP
        } else {
            studio::EDIT_BUFFER_REVERTED_TOOLTIP
        };
        let bytes = kira_i18n::format::bytes(editor.read(cx).text(cx).len() as f64);
        let actions = row(Space::S2)
            .flex_none()
            .pad_x(Space::S4)
            .pad_y(Space::S2)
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
        column(Space::S0)
            .key_context(KeyScope::Form.key_context().unwrap_or_default())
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
