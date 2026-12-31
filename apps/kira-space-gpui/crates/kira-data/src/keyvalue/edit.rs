//! Writes of a key or an object: edit, add, delete, the object body save and its download.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, EntityId, Pixels, Point, SharedString, Window, div};
use gpui_component::input::{InputEvent, InputState, SelectAll, TextareaState};
use kira_core::dialogs::confirm::{Question, Tone, irreversible};
use kira_core::tabs::OpenTab;
use kira_core::view::confirm::{ask_discard, ask_view};
use kira_core::view::dialog_host::{popover_footer, primary_button};
use kira_i18n::Arg;
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::template::encode_component;
use kira_studio::committed;
use kira_studio::data::{self, Scope};
use kira_studio::engine::EngineError;
use kira_studio::objects::Upload;
use kira_studio::page::RedisType;
use kira_studio::{Connections, path};
use kira_ui::controls::alert;
use kira_ui::controls::error_alert;
use kira_ui::forms::{InputSize, field_error, form_input, form_textarea};
use kira_ui::overlay::{Draft as Dismissal, point_popover};
use kira_ui::{Space, Width, row};
use kira_ui::{mark, text};
use kira_wire::RowValues;
use kira_wire::model::MutationRowOp;

use super::KeyValuePane;
use crate::objects;
use crate::paged::{PageHost as _, save_button};
use crate::view::{self, row_values, say, say_with};

/// A larger object body is read-only in the editor.
const OBJECT_BODY_EDIT_BYTES: f64 = 1024.0 * 1024.0;

/// A longer string value scrolls in its field.
const VALUE_MAX_ROWS: usize = 6;

/// The popover open over the pane.
pub(super) enum Draft {
    Value {
        at: Point<Pixels>,
        input: Entity<TextareaState>,
        /// What the field opened with.
        original: String,
    },
    Add {
        at: Point<Pixels>,
        name: Entity<InputState>,
        value: Entity<InputState>,
        unnamed: bool,
    },
}

impl Draft {
    /// Tells one opened form from the next.
    fn form(&self) -> EntityId {
        match self {
            Self::Value { input, .. } => input.entity_id(),
            Self::Add { name, .. } => name.entity_id(),
        }
    }
}

fn op(kind: &str, key: &[(&str, &str)], changes: &[(&str, &str)]) -> MutationRowOp {
    let filled = |cells: &[(&str, &str)]| -> Option<RowValues> {
        (!cells.is_empty()).then(|| row_values(cells))
    };
    let mut op = MutationRowOp {
        kind: kind.to_owned(),
        ..MutationRowOp::default()
    };
    if kind == "insert" {
        op.values = filled(key);
    } else {
        op.key = filled(key);
        op.changes = filled(changes);
    }
    op
}

/// The server refused because the object's permissions cannot be carried to the new version.
fn acl_unreadable(error: &EngineError) -> bool {
    error.code == "E_CONFLICT"
        && error
            .details
            .as_ref()
            .and_then(|d| d.get("aclUnreadable"))
            .and_then(serde_json::Value::as_bool)
            == Some(true)
}

/// Why the object body cannot be edited.
fn object_gate(pane: &KeyValuePane, stale: bool, cx: &mut App) -> Result<usize, SharedString> {
    if stale {
        return Err(say(studio::COMMON_CONNECTION_LOST_TOOLTIP, cx));
    }
    if let Some(reason) = view::write_gate(&pane.host.connection_id, "canUpdate", false, cx) {
        return Err(reason);
    }
    let too_large = || studio::KEY_VALUE_OBJECT_GATE_TOO_LARGE_HINT;
    let Some(page) = pane.shown.as_ref() else {
        return Err(say(too_large(), cx));
    };
    let Some(row) = (0..page.row_count).find(|&at| page.fields.text(at) == "Body") else {
        return Err(say(too_large(), cx));
    };
    if page.values.is_truncated(row) {
        return Err(say(studio::KEY_VALUE_OBJECT_GATE_PARTIAL_HINT, cx));
    }
    if page.values.text(row).contains('\u{fffd}') {
        return Err(say(studio::KEY_VALUE_OBJECT_GATE_INVALID_TEXT_HINT, cx));
    }
    match page.memory_bytes {
        Some(size) if size > OBJECT_BODY_EDIT_BYTES => {
            let (size, limit) = (bytes(size), bytes(OBJECT_BODY_EDIT_BYTES));
            let args = [
                ("size", Arg::from(size.as_str())),
                ("limit", Arg::from(limit.as_str())),
            ];
            Err(say_with(studio::KEY_VALUE_OBJECT_GATE_SIZE_LIMIT_HINT, &args, cx).into())
        }
        _ => Ok(row),
    }
}

/// What each toolbar write shows: `None` enabled, or why it is off.
pub(super) struct Gates {
    pub add: Option<SharedString>,
    pub edit: Option<SharedString>,
    pub delete: Option<SharedString>,
    pub download: bool,
}

impl KeyValuePane {
    pub(super) fn is_object(&self) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|p| p.redis_type == RedisType::Object)
    }

    fn key_name(&self) -> String {
        path::tail(&self.host.path).map_or_else(String::new, |(_, name)| name)
    }

    pub(super) fn gates(&self, cx: &mut App) -> Gates {
        let stale = self.stale(cx);
        let id = &self.host.connection_id;
        let edit = if self.is_object() {
            object_gate(self, stale, cx).err()
        } else {
            let text = self
                .shown
                .as_ref()
                .is_some_and(|p| p.redis_type == RedisType::String);
            view::write_gate(id, "canUpdate", stale, cx).or_else(|| {
                (!text).then(|| say(studio::KEY_VALUE_EDIT_TYPE_UNSUPPORTED_TOOLTIP, cx))
            })
        };
        Gates {
            add: view::write_gate(id, "canInsert", stale, cx),
            edit,
            delete: view::write_gate(id, "canDelete", stale, cx),
            download: Connections::shared(cx).read(cx).has_cap(id, "fileTransfer"),
        }
    }

    /// The row the object body is in, when the editor may change it.
    pub(super) fn editable_body(&self, cx: &mut App) -> Option<usize> {
        let stale = self.stale(cx);
        self.is_object()
            .then(|| object_gate(self, stale, cx).ok())
            .flatten()
    }

    /// Edit: a popover for a string, the cell editor for an object body.
    pub(super) fn edit_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_object() {
            if let Some(row) = self.editable_body(cx) {
                self.select_row(row, cx);
            }
            return;
        }
        let Some(page) = &self.shown else { return };
        let value = (page.row_count > 0).then(|| page.values.text(0).into_owned());
        let value = value.unwrap_or_default();
        // One line that grows, as the web's field: a one-line input would drop tabs and breaks.
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, VALUE_MAX_ROWS)
                .submit_on_enter(true)
                .default_value(value.clone())
        });
        let changed = cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify());
        self.draft_subscriptions.push(changed);
        let entered = cx.subscribe_in(&input, window, |view, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                view.save_value(window, cx);
            }
        });
        self.draft_subscriptions.push(entered);
        let at = self.edit_at.get().bottom_left();
        let original = value;
        self.open_draft(
            Draft::Value {
                at,
                input,
                original,
            },
            window,
            cx,
        );
    }

    /// Add: a popover for a key, the upload dialog for an object.
    pub(super) fn add_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_object() {
            let container = self
                .host
                .path
                .rsplit_once('/')
                .map_or("", |(parent, _)| parent);
            let upload = Upload {
                connection_id: self.host.connection_id.clone(),
                container: container.to_owned(),
                from_listing: true,
            };
            self.host
                .uploads
                .update(cx, |uploads, cx| uploads.show(upload, cx));
            return;
        }
        if let Some((mut kept, subscriptions)) = self.kept_add.take() {
            if let Draft::Add { at, .. } = &mut kept {
                *at = self.add_at.get().bottom_left();
            }
            self.draft_subscriptions = subscriptions;
            self.open_draft(kept, window, cx);
            return;
        }
        let name_hint = say(studio::KEY_VALUE_ADD_NAME_PLACEHOLDER_PLACEHOLDER, cx);
        let name = self.input(String::new(), Self::save_new_key, window, cx);
        name.update(cx, |input, cx| input.set_placeholder(name_hint, window, cx));
        let value_hint = say(studio::KEY_VALUE_ADD_VALUE_PLACEHOLDER_PLACEHOLDER, cx);
        let value = self.input(String::new(), Self::save_new_key, window, cx);
        value.update(cx, |input, cx| {
            input.set_placeholder(value_hint, window, cx)
        });
        let at = self.add_at.get().bottom_left();
        self.open_draft(
            Draft::Add {
                at,
                name,
                value,
                unnamed: false,
            },
            window,
            cx,
        );
    }

    /// An input that saves on Enter.
    fn input(
        &mut self,
        value: String,
        submit: fn(&mut Self, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let entered = cx.subscribe_in(&input, window, move |view, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                submit(view, window, cx);
            }
        });
        self.draft_subscriptions.push(entered);
        input
    }

    fn open_draft(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        match &draft {
            Draft::Value { input, .. } => {
                // Focused and selected, as the web's field. Only once the popover is drawn: the row
                // menu that opened it hands focus back to its row first.
                let input = input.clone();
                window.on_next_frame(move |window, _| {
                    window.on_next_frame(move |window, cx| {
                        input.update(cx, |input, cx| input.focus(window, cx));
                        window.dispatch_action(Box::new(SelectAll), cx);
                    });
                });
            }
            Draft::Add { name, .. } => name.update(cx, |input, cx| input.focus(window, cx)),
        }
        self.draft = Some(draft);
        self.draft_error = None;
        cx.notify();
    }

    /// Closes the popover. A new key's text is kept for the next opening.
    fn close_draft(&mut self, cx: &mut Context<Self>) {
        let subscriptions = std::mem::take(&mut self.draft_subscriptions);
        if let Some(draft @ Draft::Add { .. }) = self.draft.take() {
            self.kept_add = Some((draft, subscriptions));
        }
        self.draft_error = None;
        cx.notify();
    }

    /// A landed write takes its form with it, open or kept.
    fn saved(&mut self, form: EntityId, cx: &mut Context<Self>) {
        if self
            .kept_add
            .as_ref()
            .is_some_and(|(d, _)| d.form() == form)
        {
            self.kept_add = None;
        }
        if self.draft.as_ref().is_some_and(|d| d.form() == form) {
            self.draft = None;
            self.draft_error = None;
            self.draft_subscriptions.clear();
            cx.notify();
        }
    }

    fn form_failed(&mut self, form: EntityId, message: String) {
        match &self.draft {
            Some(draft) if draft.form() == form => self.draft_error = Some(message),
            _ => self.action_error = Some(message),
        }
    }

    /// Commits `op`, then `then` gets the outcome. A write that landed re-reads the key.
    fn commit(
        &mut self,
        op: MutationRowOp,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<(), EngineError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (view_key, at) = (&self.host.view_key, &self.host.connection_id);
        let (key, by) = (&self.host.path, cx.entity_id());
        let ops = std::slice::from_ref(&op);
        self.saving.run_in(
            window,
            cx,
            |view: &mut Self| &mut view.saving,
            |cx| committed::mutate(by, view_key, at, key, ops, None, cx),
            move |reply, view, window, cx| {
                if reply.is_ok() {
                    view.written(cx);
                }
                then(view, reply.map(drop), window, cx);
            },
        );
    }

    fn written(&mut self, cx: &mut Context<Self>) {
        self.action_error = None;
        let (connection_id, path) = (&self.host.connection_id, &self.host.path);
        let dropped = data::invalidate(connection_id, path, None::<Scope>, cx);
        cx.spawn(async move |this, cx| {
            // The cached page would answer the read, so it must be gone first.
            dropped.await.ok();
            this.update(cx, |view, cx| {
                view.load(view.here(), cx);
            })
            .ok();
        })
        .detach();
    }

    fn save_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Draft::Value { input, .. }) = &self.draft else {
            return;
        };
        if self.stale(cx) {
            return;
        }
        let (name, value) = (self.key_name(), input.read(cx).value().to_string());
        let form = input.entity_id();
        let update = op("update", &[("_key", &name)], &[("$value", &value)]);
        self.commit(update, window, cx, move |view, saved, _, cx| match saved {
            Ok(()) => view.saved(form, cx),
            Err(error) => view.form_failed(form, error.message),
        });
    }

    fn save_new_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stale = self.stale(cx);
        let Some(Draft::Add {
            name,
            value,
            unnamed,
            ..
        }) = &mut self.draft
        else {
            return;
        };
        let new = name.read(cx).value().trim().to_owned();
        *unnamed = new.is_empty();
        let value = value.read(cx).value().to_string();
        if new.is_empty() {
            cx.notify();
            return;
        }
        if stale {
            self.draft_error = Some(say(studio::COMMON_CONNECTION_LOST_ERROR, cx).to_string());
            cx.notify();
            return;
        }
        let Some(form) = self.draft.as_ref().map(Draft::form) else {
            return;
        };
        let insert = op("insert", &[("_key", &new), ("$value", &value)], &[]);
        self.commit(insert, window, cx, move |view, saved, _, cx| match saved {
            Ok(()) => {
                view.saved(form, cx);
                view.open_key(&new, cx);
            }
            Err(error) => view.form_failed(form, error.message),
        });
    }

    /// A new key opens in a tab of its own, under this key's database.
    fn open_key(&self, name: &str, cx: &mut Context<Self>) {
        let Some(database) = self.host.path.split('/').next() else {
            return;
        };
        if !database.starts_with("database:") {
            return;
        }
        let tab = OpenTab {
            kind: super::KIND.to_owned(),
            connection_id: Some(self.host.connection_id.clone()),
            path: format!("{database}/key:{}", encode_component(name)),
            state: kira_wire::Json::Null,
            workspace_id: None,
            reuse: false,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        self.host.tabs.update(cx, |tabs, cx| {
            tabs.open(tab, cx);
        });
    }

    pub(super) fn delete_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.key_name();
        let (title, body) = if self.is_object() {
            (
                studio::BROWSE_DELETE_OBJECT_CONFIRM_TITLE,
                studio::BROWSE_DELETE_OBJECT_CONFIRM_BODY,
            )
        } else {
            (
                studio::KEY_VALUE_DELETE_KEY_CONFIRM_TITLE,
                studio::KEY_VALUE_DELETE_KEY_CONFIRM_BODY,
            )
        };
        let body = say_with(body, &[("name", Arg::from(name.as_str()))], cx);
        let question = Question::delete(say(title, cx).to_string(), irreversible(&body, cx), cx);
        ask_view(question, window, cx, move |view, window, cx| {
            if view.stale(cx) {
                let lost = say(studio::COMMON_CONNECTION_LOST_ERROR, cx);
                view.action_error = Some(lost.to_string());
                cx.notify();
                return;
            }
            let delete = op("delete", &[("_key", &name)], &[]);
            view.commit(delete, window, cx, |view, deleted, _, _| {
                view.action_error = deleted.err().map(|e| e.message);
            });
        });
    }

    /// Saves the body the editor staged, guarded by the ETag it was read at.
    pub(super) fn save_object(
        &mut self,
        reset_acl: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(value) = self.object_draft.clone() else {
            return;
        };
        if self.stale(cx) {
            let lost = say(studio::COMMON_CONNECTION_LOST_ERROR, cx);
            self.object_error = Some(lost.to_string());
            cx.notify();
            return;
        }
        let name = self.key_name();
        let etag = self.shown.as_ref().and_then(|p| {
            let at = (0..p.row_count).find(|&at| p.fields.text(at) == "ETag")?;
            Some(p.values.text(at).into_owned())
        });
        let mut key = vec![("_key", name.as_str())];
        if let Some(etag) = etag.as_deref().filter(|e| !e.is_empty()) {
            key.push(("$etag", etag));
        }
        if reset_acl {
            key.push(("$aclReset", "1"));
        }
        let update = op("update", &key, &[("$value", &value)]);
        self.object_error = None;
        self.commit(update, window, cx, |view, saved, window, cx| match saved {
            Ok(()) => view.object_draft = None,
            Err(error) if acl_unreadable(&error) => view.ask_acl_reset(error.message, window, cx),
            Err(error) => view.object_error = Some(error.message),
        });
    }

    fn ask_acl_reset(&mut self, message: String, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question::danger(
            say(studio::KEY_VALUE_ACL_RESET_TITLE, cx).to_string(),
            message,
            say(studio::KEY_VALUE_ACL_RESET_CONFIRM, cx).to_string(),
        );
        ask_view(question, window, cx, |view, window, cx| {
            view.save_object(true, window, cx);
        });
    }

    pub(super) fn download(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        objects::download(
            self.host.view_key.clone(),
            self.host.connection_id.clone(),
            self.host.path.clone(),
            |view: &mut Self, failed| view.action_error = failed,
            cx,
        );
    }

    pub(super) fn draft_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = cx.entity();
        let (close, cancel) = (view.clone(), view.clone());
        let (testid, at, title, field, toggle, dismissal) = match self.draft.as_ref()? {
            Draft::Value {
                at,
                input,
                original,
            } => {
                let discard = view.clone();
                (
                    "keyvalue-edit-popover",
                    *at,
                    studio::KEY_VALUE_EDIT_VALUE_LABEL,
                    input.read(cx).presentation().focus_handle().clone(),
                    self.edit_at.clone(),
                    Dismissal::Asks {
                        dirty: input.read(cx).value().as_str() != original,
                        on_discard: Rc::new(move |window, cx| {
                            let discard = discard.clone();
                            ask_discard(window, cx, move |cx| {
                                discard.update(cx, Self::close_draft);
                            });
                        }),
                    },
                )
            }
            Draft::Add { at, name, .. } => (
                "keyvalue-add-popover",
                *at,
                studio::KEY_VALUE_ADD_TITLE,
                name.read(cx).presentation().focus_handle().clone(),
                self.add_at.clone(),
                Dismissal::Kept,
            ),
        };
        let mut popover = point_popover(testid, at)
            .width(f32::from(Width::W80.px()))
            // The popover's input holds the focus, not its surface.
            .initial_focus(&field)
            .toggle(toggle)
            .draft(dismissal)
            .on_close(move |_, cx| close.update(cx, Self::close_draft))
            .child(text(say(title, cx)));
        let (cancel_id, save_id, error_id, save): (
            _,
            _,
            _,
            fn(&mut Self, &mut Window, &mut Context<Self>),
        ) = match self.draft.as_ref()? {
            Draft::Value { input, .. } => {
                let label = say(studio::KEY_VALUE_EDIT_VALUE_LABEL, cx);
                popover = popover.child(
                    form_textarea("keyvalue-edit-input", input)
                        .label(label)
                        .size(InputSize::Fluid),
                );
                (
                    "keyvalue-edit-cancel",
                    "keyvalue-edit-save",
                    "keyvalue-edit-error",
                    Self::save_value,
                )
            }
            Draft::Add {
                name,
                value,
                unnamed,
                ..
            } => {
                popover = popover.child(
                    form_input("keyvalue-add-name", name)
                        .label(say(common::FIELD_NAME_LABEL, cx))
                        .invalid(*unnamed),
                );
                if *unnamed {
                    let message = say(studio::KEY_VALUE_ADD_NAME_REQUIRED_ERROR, cx);
                    popover = popover.child(field_error("keyvalue-add-name-error", message));
                }
                popover = popover.child(
                    form_input("keyvalue-add-value", value)
                        .label(say(common::FIELD_VALUE_LABEL, cx)),
                );
                (
                    "keyvalue-add-cancel",
                    "keyvalue-add-save",
                    "keyvalue-add-error",
                    Self::save_new_key,
                )
            }
        };
        for strip in error_alert(error_id, self.draft_error.clone()) {
            popover = popover.child(strip);
        }
        let save_label = say(common::ACTION_SAVE_LABEL, cx);
        let action = primary_button(save_id, save_label, Tone::Primary)
            .pending(self.saving.pending())
            .disabled(self.saving.pending())
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| save(view, window, cx));
            });
        let buttons = popover_footer(
            cancel_id,
            action,
            move |_, cx| cancel.update(cx, Self::close_draft),
            cx,
        );
        Some(popover.child(buttons).into_any_element())
    }

    /// The staged object body waits for Save.
    pub(super) fn pending_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.object_draft.as_ref()?;
        let message = match &self.object_error {
            Some(error) => say_with(
                studio::KEY_VALUE_OBJECT_EDIT_PENDING_ERROR_STATUS,
                &[("error", Arg::from(error.as_str()))],
                cx,
            ),
            None => say(studio::KEY_VALUE_OBJECT_EDIT_PENDING_STATUS, cx).into(),
        };
        let view = cx.entity();
        let save = save_button("keyvalue-object-edit-save", self.saving.pending(), cx).on_press(
            move |window, cx| {
                view.update(cx, |view, cx| view.save_object(false, window, cx));
            },
        );
        let note = mark("keyvalue-object-edit-note", div().child(text(message)));
        let strip = alert(kira_ui::controls::AlertVariant::Warn)
            .strip(true)
            .child(row(Space::S4).child(note).child(save));
        Some(mark("keyvalue-object-edit-pending", strip).into_any_element())
    }
}
