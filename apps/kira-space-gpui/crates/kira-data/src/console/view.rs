//! The SQL console: the `console` tab of a connection.

mod cell;
mod documents;
mod explain;
mod keyvalue;
mod plan;
mod results;
mod saved;
mod schema;
mod search;
mod session;
pub(super) use schema::{Held, hold};

use gpui::relative;
use kira_ui::row;
use kira_ui::scale::CONSOLE_EDITOR_SHARE;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Height, Space, column};
use std::collections::HashMap;
use std::rc::Rc;

use crate::celleditor::{self, CellPanel, Selected};
use crate::doc_list::ListState;
use crate::field_sample::FieldSample;
use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div,
};
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::layout::LayoutStore;
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::store::TabsStore;
use kira_core::tabs::{Redraw, TabIcon, TabKind};
use kira_core::view::run_state::{observe_ops, run_state};
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_grid::{GridEvent, GridMarks, GridView};
use kira_i18n::format::system_locale;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator};
use kira_studio::tree::Tree;
use kira_ui::timer::Interval;

use kira_core::shortcuts::chord;
use kira_studio::sql::{Formatted, SqlDialect, split_statements, statement_at_offset};
use kira_studio::view_op::Status;
use kira_studio::{Connections, path};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::overlay::tooltip_card;
use kira_ui::{mark, text};
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

use super::language::Formatter;
use super::run::Body;
use super::{ConsoleRun, run, run_all, run_statement};
use crate::find::{self, Find};
use crate::grid::source::Empty;
use crate::view::{self, patch_tab};
use crate::view::{say, say_with};
use kira_core::dialogs::context_menu::MenuItem;
use kira_studio::tree::reveal_menu;

pub(crate) const KIND: &str = "console";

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

    fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
        reveal_menu(tab, cx)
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

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        view::rail_colour(tab, cx)
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        session::has_open(tab_id, cx)
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        vec![session::watch(redraw, cx)]
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        session::closed(tab_id, cx);
    }

    fn module(&self) -> Option<&'static str> {
        Some("studio")
    }
}

pub(super) fn editor_language(kind: &str) -> EditorLanguage {
    EditorLanguage::of_connection(kind, SqlDialect::of_kind(kind).is_some())
}

/// Scripts up to this are formatted in place, as the web's `INLINE_CHARS`.
const INLINE_BYTES: usize = 64 * 1024;

pub(crate) struct ConsoleView {
    tab_id: String,
    connection_id: String,
    path: String,
    /// The connection's kind, which picks the dialect and the language.
    kind: String,
    tabs: Entity<TabsStore>,
    editor: Entity<Editor>,
    grid: Entity<GridView>,
    cell_panel: Entity<CellPanel>,
    /// The result cell the panel shows.
    cell: Option<Selected>,
    layout: Entity<LayoutStore>,
    shown: search::Shown,
    find: Find,
    run: ConsoleRun,
    new_result_set: bool,
    /// Connecting ahead of a run.
    starting: bool,
    connect_error: Option<String>,
    format_error: Option<String>,
    format_warning: Option<String>,
    format_note: Option<String>,
    /// The format of a large script, off the UI thread.
    formatting: Option<Task<()>>,
    explain_error: Option<String>,
    /// Whether Explain takes the statement, for the text and caret last looked at.
    can_explain: Option<(SharedString, usize, bool)>,
    /// What the check before the last run found.
    warning: Option<explain::Warning>,
    /// The check's own operation, which Stop cancels too.
    explain_op: Option<String>,
    /// The list state of each document result, by its `seq`.
    lists: HashMap<u64, ListState>,
    /// The row state of each key-value result, by its `seq`.
    kvs: HashMap<u64, keyvalue::KvState>,
    plan: plan::PlanUi,
    saved: saved::Saved,
    schema: schema::Schema,
    keys: Vec<Registration>,
    /// The check ahead of a run. Dropping it stops waiting for the reply.
    checking: Option<Task<()>>,
    tr: Translator,
    /// Redraws the running time.
    tick: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl ConsoleView {
    pub(crate) fn new(
        tab: &TabRecord,
        tabs: Entity<TabsStore>,
        layout: Entity<LayoutStore>,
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
        let fresh = typed.is_empty();
        let editor = Editor::new(options, typed, window, cx);
        if fresh {
            // Deferred: the menu that opened the tab hands focus back first.
            let editor = editor.clone();
            window.defer(cx, move |window, cx| {
                editor.update(cx, |editor, cx| editor.focus(window, cx));
            });
        }
        let grid = cx.new(|_| GridView::new(Rc::new(Empty)).with_marks(GridMarks::CONSOLE_RESULT));
        let cell_panel = cx.new(|cx| CellPanel::new(tab.id.clone(), true, window, cx));
        let find = Find::new(window, cx);
        let tree = Tree::shared(cx);
        let mut subscriptions = vec![
            find.subscribe(window, cx),
            cx.observe_self(Self::schema_answered),
            cx.observe(&connections, |view, _, cx| {
                view.forget_lost(cx);
                view.refresh_names(cx);
            }),
            cx.observe(&tree, |view, _, cx| view.refresh_names(cx)),
            cx.observe_global::<FieldSample>(Self::serve_language),
            // Explain follows the statement under the caret.
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.subscribe_in(&editor, window, |view, _, event, _, cx| {
                if *event == EditorEvent::Changed {
                    view.edited(cx);
                }
            }),
            cx.subscribe_in(&grid, window, |view, _, event, window, cx| match *event {
                GridEvent::Menu { row, column, at } => {
                    view.cell_menu(row, column, at, window, cx);
                }
                GridEvent::HeaderMenu { column, at } => {
                    view.column_menu(column, at, window, cx);
                }
                GridEvent::Selection { .. } => view.selected_cell(cx),
                _ => {}
            }),
            cx.subscribe_in(&cell_panel, window, |view, _, event, window, cx| {
                view.on_panel(event, window, cx);
            }),
            cx.observe(&layout, |_, _, cx| cx.notify()),
        ];
        subscriptions.extend(observe_ops(cx));
        let mut view = Self {
            tab_id: tab.id.clone(),
            connection_id,
            path: tab.path.clone(),
            kind,
            tabs,
            editor,
            grid,
            cell_panel,
            cell: None,
            layout,
            shown: search::Shown::default(),
            find,
            run: ConsoleRun::default(),
            new_result_set: state["newResultSet"].as_bool().unwrap_or(true),
            starting: false,
            connect_error: None,
            format_error: None,
            format_warning: None,
            format_note: None,
            formatting: None,
            explain_error: None,
            can_explain: None,
            warning: None,
            explain_op: None,
            lists: HashMap::new(),
            kvs: HashMap::new(),
            plan: plan::PlanUi::default(),
            saved: saved::Saved::default(),
            schema: schema::Schema::default(),
            keys: Vec::new(),
            checking: None,
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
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
        patch_tab(&self.tabs, &self.tab_id, KIND, &patch, cx);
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
        view::connect(&self.connection_id, cx, |view: &mut Self, result, cx| {
            view.starting = false;
            if view.connected(cx) {
                then(view, cx);
            } else {
                view.connect_error =
                    Some(result.err().unwrap_or_else(|| {
                        say(studio::CONSOLE_CONNECT_FAILED_ERROR, cx).to_string()
                    }));
            }
        });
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

    fn format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.formatting.is_some() {
            return;
        }
        let typed = self.typed(cx);
        let cursor = self.editor.read(cx).cursor(cx);
        self.clear_messages();
        let Some(formatter) = self
            .language(cx)
            .and_then(|language| Formatter::of(&language))
        else {
            return;
        };
        if typed.len() <= INLINE_BYTES {
            let out = formatter.run(&typed);
            self.formatted(typed, cursor, out, window, cx);
            return;
        }
        self.formatting = Some(cx.spawn_in(window, async move |view, cx| {
            let text = typed.clone();
            let out = cx
                .background_executor()
                .spawn(async move { formatter.run(&text) })
                .await;
            view.update_in(cx, |view, window, cx| {
                view.formatting = None;
                if view.typed(cx) == typed {
                    view.formatted(typed, cursor, out, window, cx);
                } else {
                    let note = studio::CONSOLE_FORMAT_STALE_BODY;
                    view.format_note = Some(say(note, cx).to_string());
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn formatted(
        &mut self,
        typed: SharedString,
        cursor: usize,
        out: Formatted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Formatted {
            text: formatted,
            failures,
            ok,
        } = out;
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
            key(ShortcutId::ViewFind, find::open),
        ];
    }

    fn plan_shown(&self) -> bool {
        let active = self.run.results.active();
        active.is_some_and(|r| matches!(r.page, Body::Plan(_)))
    }

    fn toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let can = self.can_explain(cx);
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
        let icon_button =
            |id: &'static str, icon: &'static str| button(id, icon).size(ButtonSize::KiraIcon);
        let running = self.run.status() == Status::Loading;
        let formats = self.kind == "mongodb" || SqlDialect::of_kind(&self.kind).is_some();
        let typed = !self.typed(cx).trim().is_empty();
        let connected = Connections::shared(cx).read(cx).status(&self.connection_id) == "connected";
        let new_set = if self.new_result_set {
            studio::CONSOLE_NEW_RESULT_SET_ADD_TOOLTIP
        } else {
            studio::CONSOLE_NEW_RESULT_SET_REPLACE_TOOLTIP
        };
        row(Space::S3)
            .flex_wrap()
            .pad_x(Space::S4)
            .min_h(Height::Bar.px())
            .child(
                icon_button("console-refresh", "refresh")
                    .tooltip(tooltip_card(say(common::ACTION_REFRESH_LABEL, cx)))
                    .disabled(connected || self.starting)
                    .on_press(press(|view, _, cx| view.reconnect(cx))),
            )
            .child(
                icon_button("console-stop", "debug-stop")
                    .tooltip(tooltip_card(say(common::ACTION_STOP_LABEL, cx)))
                    .disabled(!running)
                    .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(
                action_button("console-run-statement")
                    .icon("play")
                    .label(say(common::ACTION_RUN_LABEL, cx))
                    .variant(ButtonVariant::DialogPrimary)
                    .tooltip(
                        tooltip_card(say(studio::CONSOLE_RUN_TOOLTIP, cx))
                            .shortcut(chord(ShortcutId::ViewRun, cx)),
                    )
                    .pending(self.busy())
                    .on_press(press(|view, _, cx| view.run_current(cx))),
            )
            .child(
                button("console-run-all", "run-all")
                    .label(say(common::ACTION_RUN_ALL_LABEL, cx))
                    .tooltip(
                        tooltip_card(say(studio::CONSOLE_RUN_ALL_TOOLTIP, cx))
                            .shortcut(chord(ShortcutId::ViewRunAll, cx)),
                    )
                    .disabled(self.busy())
                    .on_press(press(|view, _, cx| view.run_everything(cx))),
            )
            .children((self.kind != "redis").then(|| {
                button("console-format", "indent")
                    .label(say(studio::CONSOLE_FORMAT_LABEL, cx))
                    .tooltip(
                        tooltip_card(say(studio::CONSOLE_FORMAT_TOOLTIP, cx))
                            .shortcut(chord(ShortcutId::ViewFormat, cx)),
                    )
                    .disabled(!typed || !formats)
                    .on_press(press(Self::format))
            }))
            .children(self.explains().then(|| {
                let tip = if self.busy() {
                    studio::CONSOLE_EXPLAIN_RUNNING_TOOLTIP
                } else if can {
                    studio::CONSOLE_EXPLAIN_READY_TOOLTIP
                } else {
                    studio::CONSOLE_EXPLAIN_BLOCKED_TOOLTIP
                };
                button("console-explain", "list-tree")
                    .label(say(studio::CONSOLE_EXPLAIN_LABEL, cx))
                    .tooltip(
                        tooltip_card(say(tip, cx)).shortcut(chord(ShortcutId::ViewExplain, cx)),
                    )
                    .disabled(!can || self.busy())
                    .on_press(press(|view, _, cx| view.explain(cx)))
            }))
            .child(
                icon_button("console-new-result-toggle", "layers")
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
            .children((!self.plan_shown()).then(|| {
                let tip = say(studio::CONSOLE_FIND_IN_RESULT_LABEL, cx);
                icon_button("console-search", "search")
                    .tooltip(tooltip_card(tip).shortcut(chord(ShortcutId::ViewFind, cx)))
                    .pressed(self.find.open)
                    .on_press(press(|view, window, cx| {
                        if view.find.open {
                            find::close(view, window, cx);
                        } else {
                            find::open(view, window, cx);
                        }
                    }))
            }))
            .child(run_state(&self.tab_id, &self.tr, &mut self.tick, cx))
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
        let title = view::Title::new("console-target", target);
        let head = view::view_head(
            &self.connection_id,
            &self.path,
            "terminal",
            title,
            Vec::new(),
            Vec::new(),
            cx,
        );
        // The view's chords are bound in this context.
        let mut root = column(Space::S0)
            .key_context("KiraView")
            .size_full()
            .min_h_0()
            .child(head)
            .child(self.toolbar(cx))
            .children(self.strips(cx))
            .children(self.saved_popover(cx));
        // The web's `basis-2/5` editor over `basis-3/5` results.
        let mut split = column(Space::S0).flex_1().min_h_0().child(
            div()
                .flex_1()
                .flex_basis(relative(CONSOLE_EDITOR_SHARE))
                .min_h_0()
                .child(self.editor.clone()),
        );
        if !self.run.results.items().is_empty() {
            split = split.child(self.results(window, cx));
        }
        root = root.child(split);
        let selected = self.cell.clone();
        self.cell_panel
            .update(cx, |panel, cx| panel.show(selected, window, cx));
        let content = celleditor::dock(root.into_any_element(), &self.cell_panel, &self.layout, cx);
        let frame = column(Space::S0).size_full().min_h_0().child(content);
        mark("console-view", frame).data("path", self.path.clone())
    }
}
