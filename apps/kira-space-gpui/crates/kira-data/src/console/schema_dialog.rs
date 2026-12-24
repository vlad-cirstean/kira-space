//! "Schema (DDL)": pasted DDL for one connection, staged until Save.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Context, Empty, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::view::layers::{LayerSlot, LayerStack, follow};
use kira_core::view::overlays::OverlayRegistry;
use kira_editor::{Editor, EditorEvent, EditorOptions};
use kira_i18n::format::system_locale;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator};
use kira_query::client;
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::connections::Connections;
use kira_studio::sql::{SqlDialect, parse_ddl};
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::timer::Debounce;
use kira_ui::tokens::lengths;
use kira_wire::bridge::{SCHEMA_SERVICE_GET, SCHEMA_SERVICE_SET, SchemaGetArgs, SchemaSetArgs};
use kira_wire::model::ConnectionDdl;

use super::language::ConsoleLanguage;
use super::view::{Held, editor_language, hold};
use crate::view::{counted, say, say_with};

/// The summary waits this long: a parse of a large document is no per-keystroke work.
const SUMMARY_DELAY: Duration = Duration::from_millis(250);

/// The window's holder of the dialog; its view is the window host.
#[derive(Default)]
pub(crate) struct SchemaHost {
    open: Option<(Entity<SchemaDialog>, Subscription)>,
    slot: LayerSlot,
    layers: Option<Entity<LayerStack>>,
    _layers: Option<Subscription>,
}

impl SchemaHost {
    pub(crate) fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let layers = OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.layers);
        Self {
            _layers: layers.as_ref().map(|layers| follow(layers, cx)),
            layers,
            ..Self::default()
        }
    }

    pub(crate) fn open(
        &mut self,
        connection_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = cx.entity().downgrade();
        let view = cx.new(|cx| SchemaDialog::new(connection_id, host, window, cx));
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        self.open = Some((view, subscription));
        self.layer(true, window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.layer(false, window, cx);
    }

    fn layer(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(layers) = self.layers.clone() {
            self.slot.sync(shown, &layers, window, cx);
        }
        cx.notify();
    }
}

impl Render for SchemaHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((view, _)) = &self.open else {
            return Empty.into_any_element();
        };
        let top = self
            .layers
            .as_ref()
            .is_none_or(|layers| self.slot.is_top(layers, cx));
        view.update(cx, |view, _| view.top = top);
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box.
        view.clone().into_any_element()
    }
}

struct SchemaDialog {
    connection_id: String,
    name: String,
    kind: String,
    editor: Entity<Editor>,
    /// The document as last read; the draft differs from it once edited.
    loaded: String,
    stored: Held<ConnectionDdl>,
    summary: Option<SharedString>,
    parse: Debounce<Self>,
    saving: bool,
    save_error: Option<String>,
    top: bool,
    host: WeakEntity<SchemaHost>,
    _subscriptions: [Subscription; 2],
}

impl SchemaDialog {
    fn new(
        connection_id: String,
        host: WeakEntity<SchemaHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connections = Connections::shared(cx);
        let record = connections.read(cx).record(&connection_id);
        let (name, kind) = record
            .map(|r| (r.name.clone(), r.kind.clone()))
            .unwrap_or_default();
        let options = EditorOptions {
            language: editor_language(&kind),
            label: say(studio::PROJECT_SCHEMA_DIALOG_DIALOG_TITLE, cx),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, "", window, cx);
        if let Some(dialect) = SqlDialect::of_kind(&kind) {
            // Keywords and types only: the document's own names are not offered.
            let service = ConsoleLanguage::SqlKeywords(dialect)
                .service(Rc::new(Translator::new(system_locale())));
            editor.update(cx, |editor, cx| editor.set_completions(service, cx));
        }
        let subscriptions = [
            cx.observe_in(&cx.entity(), window, Self::read),
            cx.subscribe(&editor, |view, _, event, cx| {
                if *event == EditorEvent::Changed {
                    view.parse.call(cx, Self::summarise);
                    cx.notify();
                }
            }),
        ];
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |view, window, cx| {
            view.read(cx.entity(), window, cx);
        });
        let args = SchemaGetArgs {
            connection_id: connection_id.clone(),
        };
        Self {
            connection_id,
            name,
            kind,
            editor,
            loaded: String::new(),
            stored: hold(Key::new(SCHEMA_SERVICE_GET, &(args,)), cx),
            summary: None,
            parse: Debounce::new(SUMMARY_DELAY),
            saving: false,
            save_error: None,
            top: true,
            host,
            _subscriptions: subscriptions,
        }
    }

    fn dirty(&self, cx: &gpui::App) -> bool {
        self.editor.read(cx).text(cx).as_ref() != self.loaded
    }

    /// Takes a read document while the draft is untouched.
    fn read(&mut self, _: Entity<Self>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ddl) = self
            .stored
            .as_ref()
            .and_then(|(query, _): &(Query<ConnectionDdl>, _)| query.state(cx).data)
            .map(|d| d.ddl.clone())
        else {
            return;
        };
        if ddl == self.loaded || self.dirty(cx) {
            return;
        }
        self.loaded.clone_from(&ddl);
        self.editor
            .update(cx, |editor, cx| editor.set_text(ddl, window, cx));
        self.summarise(cx);
    }

    fn summarise(&mut self, cx: &mut Context<Self>) {
        let draft = self.editor.read(cx).text(cx);
        let summary = summary(&self.kind, &draft, cx);
        if summary != self.summary {
            self.summary = summary;
            cx.notify();
        }
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.close(window, cx)).ok();
    }

    fn ask_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let question = Question {
            title: say(common::DISCARD_TITLE, cx).to_string(),
            message: say(common::DISCARD_BODY, cx).to_string(),
            confirm_label: say(common::ACTION_DISCARD_LABEL, cx).to_string(),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        let answer = move |choice: Choice, cx: &mut gpui::App| {
            if choice == Choice::Confirm {
                cx.defer(move |cx| {
                    handle
                        .update(cx, |_, window, cx| {
                            view.update(cx, |view, cx| view.close(window, cx)).ok();
                        })
                        .ok();
                });
            }
        };
        overlays
            .confirm
            .update(cx, |dialog, cx| dialog.ask(question, answer, cx));
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        self.save_error = None;
        let args = SchemaSetArgs {
            connection_id: self.connection_id.clone(),
            ddl: self.editor.read(cx).text(cx).to_string(),
        };
        let call = client::call(SCHEMA_SERVICE_SET, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let reply = call.wait().await;
            this.update_in(cx, |view, window, cx| {
                view.saving = false;
                match reply {
                    Ok(saved) => {
                        // The answer is the new document: every reader takes it at once.
                        let args = SchemaGetArgs {
                            connection_id: view.connection_id.clone(),
                        };
                        if let Ok(key) = Key::new(SCHEMA_SERVICE_GET, &(args,)) {
                            client::set(&key, saved, cx);
                        }
                        view.close(window, cx);
                    }
                    Err(error) => view.save_error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn footer(&self, cx: &mut Context<Self>) -> [AnyElement; 1] {
        let note = match &self.save_error {
            Some(error) => mark(
                "schema-save-error",
                div().child(text(SharedString::from(error.clone()))),
            )
            .into_any_element(),
            None => text(say_with(
                studio::PROJECT_CONNECTION_SCOPE_HINT,
                &[("connectionName", Arg::from(self.name.as_str()))],
                cx,
            ))
            .into_any_element(),
        };
        let view = cx.entity().downgrade();
        let save = action_button("schema-save")
            .label(say(common::ACTION_SAVE_LABEL, cx))
            .variant(ButtonVariant::DialogPrimary)
            .disabled(self.saving)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.save(window, cx)).ok();
            });
        let row = div()
            .flex()
            .flex_1()
            .items_center()
            .gap(px(lengths::S_2))
            .child(div().flex_1().min_w_0().child(note))
            .child(save);
        [mark("dialog-footer", row)
            .data("slot", "dialog-footer")
            .into_any_element()]
    }
}

/// How many tables and columns the draft declares; `None` leaves the paste hint.
fn summary(kind: &str, draft: &str, cx: &gpui::App) -> Option<SharedString> {
    if draft.trim().is_empty() {
        return None;
    }
    let schema = parse_ddl(SqlDialect::of_kind(kind)?, draft);
    if schema.tables.is_empty() {
        return Some(say(studio::PROJECT_SCHEMA_DIALOG_NO_TABLES_STATUS, cx));
    }
    let columns: usize = schema.tables.iter().map(|t| t.columns.len()).sum();
    let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    let tables = counted(
        studio::PROJECT_SCHEMA_DIALOG_TABLES_STATUS,
        count(schema.tables.len()),
        cx,
    );
    let columns = counted(studio::GRID_COLUMN_COUNT_STATUS, count(columns), cx);
    Some(
        say_with(
            common::COMMA_PAIR_LABEL,
            &[
                ("first", Arg::from(tables.as_ref())),
                ("second", Arg::from(columns.as_ref())),
            ],
            cx,
        )
        .into(),
    )
}

impl Render for SchemaDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title: SharedString = if self.name.is_empty() {
            say(studio::PROJECT_SCHEMA_DIALOG_DIALOG_TITLE, cx)
        } else {
            say_with(
                studio::PROJECT_SCHEMA_DIALOG_DIALOG_NAMED_TITLE,
                &[("connectionName", Arg::from(self.name.as_str()))],
                cx,
            )
            .into()
        };
        let hint = self.summary.clone().unwrap_or_else(|| {
            say_with(
                studio::PROJECT_SCHEMA_DIALOG_PASTE_HINT_HINT,
                &[
                    ("pgDump", Arg::from("pg_dump --schema-only")),
                    ("showCreate", Arg::from("SHOW CREATE TABLE")),
                    ("sqliteSchema", Arg::from(".schema")),
                ],
                cx,
            )
            .into()
        });
        let view = cx.entity().downgrade();
        let discard = view.clone();
        let [footer] = self.footer(cx);
        dialog("schema-dialog", title, say(common::ACTION_CLOSE_LABEL, cx))
            .size(DialogSize::Xl)
            .fixed_height(true)
            .dirty(self.dirty(cx))
            .top(self.top)
            .keep_on_outside_click()
            .on_close(move |window, cx| {
                view.update(cx, |view, cx| view.close(window, cx)).ok();
            })
            .on_discard(move |window, cx| {
                discard
                    .update(cx, |view, cx| view.ask_discard(window, cx))
                    .ok();
            })
            .body(text(say(studio::PROJECT_SCHEMA_DIALOG_INTRO_BODY, cx)))
            .body(div().flex_1().min_h_0().child(self.editor.clone()))
            .body(mark(
                "schema-parse-summary",
                alert(AlertVariant::Info).child(text(hint)),
            ))
            .footer(footer)
    }
}
