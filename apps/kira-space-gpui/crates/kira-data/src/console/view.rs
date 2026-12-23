//! The SQL console: the `console` tab of a connection.

mod explain;
mod plan;
mod results;
mod saved;
mod schema;
pub(super) use schema::{Held, hold};

use std::rc::Rc;

use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    div,
};
use kira_core::commands::{Commands, Registration};
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{TabIcon, TabKind};
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_grid::{GridEvent, GridView};
use kira_i18n::format::system_locale;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator};
use kira_studio::engine::EngineError;
use kira_studio::tree::Tree;

use kira_studio::sql::{
    Failure, Formatted, RunOutcome, SessionEnd, SqlDialect, Target, Transactions, split_statements,
    statement_at_offset,
};
use kira_studio::view_op::{Status, new_op_id};
use kira_studio::{Connections, path};
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::overlay::tooltip_card;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

use super::{ConsoleRun, Executed, execute, format_console, outcome, run, run_all, run_statement};
use crate::grid::source::Empty;
use crate::view::{say, say_with};

pub(crate) const KIND: &str = "console";

/// The sessions console tabs ran on, for what closing one must end.
#[derive(Default)]
struct Sessions(Transactions);

impl Global for Sessions {}

/// Ends what a closed tab's session still has open.
fn end(end: SessionEnd, tab_id: &str, cx: &mut App) {
    let target = end.target;
    let reply = execute(
        &new_op_id(),
        tab_id,
        &target.connection_id,
        &target.path,
        &end.statements,
        cx,
    );
    // The tab is gone, so no view is left to show a failure.
    cx.spawn(async move |_| drop(reply.await)).detach();
}

pub(crate) struct ConsoleKind;

fn state_of(stored: &Json) -> Json {
    json!({
        "text": stored.get("text").and_then(Json::as_str).unwrap_or_default(),
        "newResultSet": stored.get("newResultSet").and_then(Json::as_bool).unwrap_or(true),
    })
}

impl TabKind for ConsoleKind {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        stored.is_object().then(|| state_of(&stored))
    }

    fn default_state(&self) -> Json {
        state_of(&Json::Null)
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        state_of(&tab.state)
    }

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString {
        path::tail(&tab.path).map_or_else(
            || say(studio::CONSOLE_TARGET_FALLBACK_LABEL, cx),
            |(_, name)| name.into(),
        )
    }

    fn icon(&self, _tab: &TabRecord, _cx: &App) -> TabIcon {
        TabIcon::Named("terminal".into())
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        if let Some(open) = cx.default_global::<Sessions>().0.take(tab_id) {
            end(open, tab_id, cx);
        }
    }

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

pub(super) fn editor_language(kind: &str) -> EditorLanguage {
    match kind {
        "mongodb" => EditorLanguage::Mongo,
        "redis" => EditorLanguage::Redis,
        kind if SqlDialect::of_kind(kind).is_some() => EditorLanguage::Sql,
        _ => EditorLanguage::Text,
    }
}

pub(crate) struct ConsoleView {
    tab_id: String,
    connection_id: String,
    path: String,
    /// The connection's kind, which picks the dialect and the language.
    kind: String,
    tabs: Entity<TabsStore>,
    editor: Entity<Editor>,
    grid: Entity<GridView>,
    run: ConsoleRun,
    new_result_set: bool,
    /// Connecting ahead of a run.
    starting: bool,
    connect_error: Option<String>,
    format_error: Option<String>,
    format_warning: Option<String>,
    format_note: Option<String>,
    explain_error: Option<String>,
    /// What the check before the last run found.
    warning: Option<explain::Warning>,
    /// The check's own operation, which Stop cancels too.
    explain_op: Option<String>,
    plan: plan::PlanUi,
    saved: saved::Saved,
    schema: schema::Schema,
    keys: Vec<Registration>,
    /// Dropping it stops waiting for the reply.
    running: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ConsoleView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connections = Connections::shared(cx);
        let connection_id = tab.connection_id.clone().unwrap_or_default();
        let kind = connections
            .read(cx)
            .record(&connection_id)
            .map(|c| c.kind.clone())
            .unwrap_or_default();
        let state = state_of(&tab.state);
        let options = EditorOptions {
            language: editor_language(&kind),
            label: say(studio::CONSOLE_TARGET_FALLBACK_LABEL, cx),
            flush: true,
            ..EditorOptions::default()
        };
        let typed = state["text"].as_str().unwrap_or_default().to_owned();
        let editor = Editor::new(options, typed, window, cx);
        let grid = cx.new(|_| GridView::new(Rc::new(Empty)));
        let tree = Tree::shared(cx);
        let subscriptions = vec![
            cx.observe_self(Self::schema_answered),
            cx.observe(&connections, |view, _, cx| view.refresh_names(cx)),
            cx.observe(&tree, |view, _, cx| view.refresh_names(cx)),
            // Explain follows the statement under the caret.
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.subscribe_in(&editor, window, |view, _, event, _, cx| {
                if *event == EditorEvent::Changed {
                    view.edited(cx);
                }
            }),
            cx.subscribe_in(&grid, window, |view, _, event, window, cx| {
                if let GridEvent::Menu { row, column, at } = *event {
                    view.cell_menu(row, column, at, window, cx);
                }
            }),
        ];
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id,
            path: tab.path.clone(),
            kind,
            tabs,
            editor,
            grid,
            run: ConsoleRun::default(),
            new_result_set: state["newResultSet"].as_bool().unwrap_or(true),
            starting: false,
            connect_error: None,
            format_error: None,
            format_warning: None,
            format_note: None,
            explain_error: None,
            warning: None,
            explain_op: None,
            plan: plan::PlanUi::default(),
            saved: saved::Saved::default(),
            schema: schema::Schema::default(),
            keys: Vec::new(),
            running: None,
            _subscriptions: subscriptions,
        };
        view.read_ddl(cx);
        view.serve_language(cx);
        view.refresh_names(cx);
        view
    }

    fn connected(&self, cx: &mut App) -> bool {
        Connections::shared(cx).read(cx).status(&self.connection_id) == "connected"
    }

    fn serve_language(&mut self, cx: &mut Context<Self>) {
        let Some(language) = self.language(cx) else {
            return;
        };
        let service = language.service(Rc::new(Translator::new(system_locale())));
        self.editor.update(cx, |editor, cx| {
            editor.set_completions(service.clone(), cx);
            editor.set_hover(service.clone(), cx);
            editor.set_diagnostics(service, cx);
        });
    }

    fn typed(&self, cx: &App) -> SharedString {
        self.editor.read(cx).text(cx)
    }

    fn patch(&mut self, patch: Json, cx: &mut Context<Self>) {
        self.tabs.update(cx, |tabs, cx| {
            tabs.patch_tab_state(&self.tab_id, KIND, &patch, true, cx);
        });
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        self.patch(json!({ "text": typed.as_ref() }), cx);
        self.clear_messages();
        self.warning = None;
        cx.notify();
    }

    fn clear_messages(&mut self) {
        self.connect_error = None;
        self.format_error = None;
        self.format_warning = None;
        self.format_note = None;
        self.explain_error = None;
    }

    fn busy(&self) -> bool {
        self.starting || self.run.status() == Status::Loading
    }

    /// Restores the session; no statement runs again.
    fn reconnect(&mut self, cx: &mut Context<Self>) {
        self.with_connection(|_, cx| cx.notify(), cx);
    }

    /// Runs `then` with the connection up, connecting first when it is not.
    fn with_connection(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.connect_error = None;
        if self.connected(cx) {
            return then(self, cx);
        }
        self.starting = true;
        let done =
            Connections::shared(cx).update(cx, |all, cx| all.connect(&self.connection_id, cx));
        cx.spawn(async move |this, cx| {
            let result = done.await;
            this.update(cx, |view, cx| {
                view.starting = false;
                if view.connected(cx) {
                    then(view, cx);
                } else {
                    view.connect_error = Some(result.err().map_or_else(
                        || say(studio::CONSOLE_CONNECT_FAILED_ERROR, cx).to_string(),
                        |error| error.to_string(),
                    ));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn run_current(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let (typed, cursor) = (editor.text(cx), editor.cursor(cx));
        if let Some(statement) = run_statement(&typed, cursor, &self.kind) {
            self.start(vec![statement], cx);
        }
    }

    /// Runs a logged command's statements; the editor stays as it is.
    pub(crate) fn rerun(&mut self, command: &str, cx: &mut Context<Self>) {
        self.start(run_all(command, &self.kind), cx);
    }

    fn run_everything(&mut self, cx: &mut Context<Self>) {
        let statements = run_all(&self.typed(cx), &self.kind);
        self.start(statements, cx);
    }

    fn start(&mut self, statements: Vec<String>, cx: &mut Context<Self>) {
        if self.busy() || statements.is_empty() {
            return;
        }
        self.explain_error = None;
        self.warning = None;
        self.with_connection(
            move |view, cx| {
                let op_id = view.run.begin();
                view.check_then_send(op_id, statements, cx);
            },
            cx,
        );
    }

    fn send(&mut self, op_id: String, statements: Vec<String>, cx: &mut Context<Self>) {
        let reply = execute(
            &op_id,
            &self.tab_id,
            &self.connection_id,
            &self.path,
            &statements,
            cx,
        );
        self.running = Some(cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| view.landed(&op_id, &statements, reply, cx))
                .ok();
        }));
        cx.notify();
    }

    fn landed(
        &mut self,
        op_id: &str,
        statements: &[String],
        reply: Result<Executed, EngineError>,
        cx: &mut Context<Self>,
    ) {
        self.track(statements, outcome(&reply), cx);
        self.run.landed(op_id, reply, self.new_result_set);
        self.show_active(cx);
    }

    fn track(&mut self, statements: &[String], outcome: RunOutcome, cx: &mut Context<Self>) {
        let target = Target {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
        };
        cx.default_global::<Sessions>();
        cx.update_global::<Sessions, _>(|sessions, _| {
            sessions
                .0
                .track(&self.tab_id, &self.kind, target, statements, outcome);
        });
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.run.stop() {
            // The engine may have applied statements before the cancel reached it.
            self.track(
                &[],
                RunOutcome {
                    failed: Some(Failure::default()),
                    open: None,
                },
                cx,
            );
            kira_studio::data::cancel(&op_id, cx);
            if let Some(explain_op) = self.explain_op.take() {
                kira_studio::data::cancel(&explain_op, cx);
            }
            self.running = None;
        }
        cx.notify();
    }

    fn format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        let cursor = self.editor.read(cx).cursor(cx);
        self.clear_messages();
        let Some(language) = self.language(cx) else {
            return;
        };
        let Some(Formatted {
            text: formatted,
            failures,
            ok,
        }) = format_console(&language, &typed)
        else {
            return;
        };
        let options = run::lex_options(&self.kind);
        let before = split_statements(&typed, &options);
        let first = failures.first().map(|(at, reason)| {
            let text = say_with(reason.message, &reason.params, cx);
            (*at, text)
        });
        if !ok {
            self.format_error = Some(first.map_or_else(
                || say(studio::CONSOLE_FORMAT_FAILED_ERROR, cx).to_string(),
                |(_, reason)| reason,
            ));
            cx.notify();
            return;
        }
        if let Some((at, reason)) = first {
            let args = [
                ("formatted", Arg::from(before.len() - failures.len())),
                ("count", Arg::from(before.len())),
                ("index", Arg::from(at + 1)),
                ("reason", Arg::from(reason)),
            ];
            self.format_warning = Some(say_with(studio::CONSOLE_FORMAT_PARTIAL_ERROR, &args, cx));
        } else if formatted == typed.as_ref() {
            let note = if self.kind == "clickhouse" {
                studio::CONSOLE_FORMAT_ALREADY_CLICKHOUSE_BODY
            } else {
                studio::CONSOLE_FORMAT_ALREADY_BODY
            };
            self.format_note = Some(say(note, cx).to_string());
        }
        if formatted != typed.as_ref() {
            // The caret stays in its statement, so Run statement still takes that one.
            let held = statement_at_offset(&before, &typed, cursor)
                .and_then(|held| before.iter().position(|s| s.start == held.start));
            let caret = held.and_then(|at| {
                let after = split_statements(&formatted, &options);
                let target = after.get(at)?;
                let body = &formatted[target.start..target.end];
                Some(target.start + body.len() - body.trim_start().len())
            });
            self.editor.update(cx, |editor, cx| {
                editor.set_text(formatted, window, cx);
                if let Some(caret) = caret {
                    editor.set_selection(caret..caret, cx);
                }
            });
            let typed = self.typed(cx);
            self.patch(json!({ "text": typed.as_ref() }), cx);
        }
        cx.notify();
    }

    fn register(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = |id, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = cx.entity().downgrade();
            Commands::register(
                window,
                id,
                move |window, cx| {
                    view.update(cx, |view, cx| run(view, window, cx)).ok();
                },
                cx,
            )
        };
        self.keys = vec![
            key(ShortcutId::ViewRun, |view, _, cx| view.run_current(cx)),
            key(ShortcutId::ViewRunAll, |view, _, cx| {
                view.run_everything(cx)
            }),
            key(ShortcutId::ViewFormat, Self::format),
            key(ShortcutId::ViewExplain, |view, _, cx| view.explain(cx)),
        ];
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let press = |run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| run(view, window, cx));
            }
        };
        let button = |id: &'static str, icon: &'static str| {
            action_button(id).icon(icon).variant(ButtonVariant::Toolbar)
        };
        let running = self.run.status() == Status::Loading;
        let formats = self.kind == "mongodb" || SqlDialect::of_kind(&self.kind).is_some();
        let typed = !self.typed(cx).trim().is_empty();
        let connected = Connections::shared(cx).read(cx).status(&self.connection_id) == "connected";
        let new_set = if self.new_result_set {
            studio::CONSOLE_NEW_RESULT_SET_ADD_TOOLTIP
        } else {
            studio::CONSOLE_NEW_RESULT_SET_REPLACE_TOOLTIP
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .child(
                button("console-refresh", "refresh")
                    .tooltip(tooltip_card(say(common::ACTION_REFRESH_LABEL, cx)))
                    .disabled(connected || self.starting)
                    .on_press(press(|view, _, cx| view.reconnect(cx))),
            )
            .child(
                button("console-stop", "debug-stop")
                    .tooltip(tooltip_card(say(common::ACTION_STOP_LABEL, cx)))
                    .disabled(!running)
                    .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(
                action_button("console-run-statement")
                    .icon("play")
                    .label(say(common::ACTION_RUN_LABEL, cx))
                    .variant(ButtonVariant::DialogPrimary)
                    .tooltip(tooltip_card(say(studio::CONSOLE_RUN_TOOLTIP, cx)))
                    .pending(self.busy())
                    .on_press(press(|view, _, cx| view.run_current(cx))),
            )
            .child(
                button("console-run-all", "run-all")
                    .label(say(common::ACTION_RUN_ALL_LABEL, cx))
                    .tooltip(tooltip_card(say(studio::CONSOLE_RUN_ALL_TOOLTIP, cx)))
                    .disabled(self.busy())
                    .on_press(press(|view, _, cx| view.run_everything(cx))),
            )
            .children((self.kind != "redis").then(|| {
                button("console-format", "indent")
                    .label(say(studio::CONSOLE_FORMAT_LABEL, cx))
                    .tooltip(tooltip_card(say(studio::CONSOLE_FORMAT_TOOLTIP, cx)))
                    .disabled(!typed || !formats)
                    .on_press(press(Self::format))
            }))
            .children(self.explains().then(|| {
                let can = self.explainable(cx).is_some();
                let tip = if self.busy() {
                    studio::CONSOLE_EXPLAIN_RUNNING_TOOLTIP
                } else if can {
                    studio::CONSOLE_EXPLAIN_READY_TOOLTIP
                } else {
                    studio::CONSOLE_EXPLAIN_BLOCKED_TOOLTIP
                };
                button("console-explain", "list-tree")
                    .label(say(studio::CONSOLE_EXPLAIN_LABEL, cx))
                    .tooltip(tooltip_card(say(tip, cx)))
                    .disabled(!can || self.busy())
                    .on_press(press(|view, _, cx| view.explain(cx)))
            }))
            .child(
                button("console-new-result-toggle", "layers")
                    .tooltip(tooltip_card(say(new_set, cx)))
                    .pressed(!self.new_result_set)
                    .on_press(press(|view, _, cx| {
                        view.new_result_set = !view.new_result_set;
                        let on = view.new_result_set;
                        view.patch(json!({ "newResultSet": on }), cx);
                        cx.notify();
                    })),
            )
            .child(
                button("console-saved-toggle", "bookmark")
                    .label(say(studio::CONSOLE_SAVED_MENU_TITLE, cx))
                    .on_press(press(|view, window, cx| view.toggle_saved(window, cx))),
            )
    }

    fn strips(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let error = self
            .run
            .error()
            .filter(|_| self.run.status() == Status::Error)
            .map(|e| e.message.clone());
        let strips = [
            ("console-error", AlertVariant::Error, error),
            (
                "console-format-error",
                AlertVariant::Error,
                self.format_error.clone(),
            ),
            (
                "console-format-warning",
                AlertVariant::Warn,
                self.format_warning.clone(),
            ),
            (
                "console-format-note",
                AlertVariant::Info,
                self.format_note.clone(),
            ),
            (
                "console-connect-error",
                AlertVariant::Error,
                self.connect_error.clone(),
            ),
            (
                "console-explain-error",
                AlertVariant::Error,
                self.explain_error.clone(),
            ),
        ];
        strips
            .into_iter()
            .filter_map(|(id, variant, message)| {
                let strip = alert(variant).strip(true).child(text(message?));
                Some(mark(id, strip).into_any_element())
            })
            .chain(self.warning_strip(cx))
            .collect()
    }
}

impl Render for ConsoleView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the drawn tab renders, so it is the one that holds the keys.
        self.register(window, cx);
        let target = path::tail(&self.path).map_or_else(
            || say(studio::CONSOLE_TARGET_FALLBACK_LABEL, cx),
            |(_, name)| name.into(),
        );
        let head = div()
            .px_2()
            .py_1()
            .child(mark("console-target", div().child(text(target))));
        // The view's chords are bound in this context.
        let mut root = div()
            .key_context("KiraView")
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(head)
            .child(self.toolbar(cx))
            .children(self.strips(cx))
            .child(div().flex_1().min_h_0().child(self.editor.clone()))
            .children(self.saved_popover(cx));
        if !self.run.results.items().is_empty() {
            root = root.child(self.results(cx));
        }
        mark("console-view", root).data("path", self.path.clone())
    }
}
