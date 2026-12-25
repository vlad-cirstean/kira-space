//! The Operations dock: the op log's toolbar, its rows as a tree and the expanded ones.

mod detail;
mod runs;
mod toolbar;
mod tree;
mod words;

use kira_ui::scale;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable as _,
    KeyDownEvent, ListAlignment, ListState, Pixels, Point, Subscription, Window, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::actions::{Actions, OpenRun, RerunStatements, RunAction, RunVerb};
use kira_core::announce::announce;
use kira_core::clock::Clock;
use kira_core::mode::ModeStore;
use kira_core::oplog::{self, OpLog};
use kira_core::persisted::Persisted;
use kira_core::runs::{RunList, is_live, run_report};
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{automations, common, studio, workbench};
use kira_studio::Connections;
use kira_ui::overlay::menu::{MenuEntry, Row as MenuRow};
use kira_ui::timer::Interval;
use kira_wire::oplog::Record;

use tree::TreeRow;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    id: String,
    row: TreeRow,
    detail: bool,
}

/// The open menu; its entries are built at each draw, so a checkbox shows its state.
#[derive(Clone)]
struct Menu {
    at: Point<Pixels>,
    /// The row's id; `None` is the facet menu.
    row: Option<String>,
}

pub(crate) struct OpsPanel {
    log: Option<Entity<OpLog>>,
    connections: Entity<Connections>,
    runs: Entity<RunList>,
    tabs: Entity<TabsStore>,
    mode: Entity<ModeStore>,
    filter: Entity<InputState>,
    expanded: HashSet<String>,
    /// What the list draws, in order; `records` holds what `Item::row::at` indexes.
    items: Rc<Vec<Item>>,
    records: Rc<Vec<Record>>,
    /// The log, the names it is searched by or the open rows changed since `arrange`.
    stale: bool,
    list: ListState,
    /// The row holding the tab stop.
    active: Option<String>,
    /// Whether the user chose the active row: until then it only holds the tab stop, unfilled.
    picked: bool,
    focus: FocusHandle,
    width: f32,
    /// The rows overflow, so they leave the scrollbar its room.
    gutter: bool,
    menu: Option<Menu>,
    tr: Translator,
    tick: Option<Interval>,
    /// The row whose command was just copied; its button shows the check.
    copied: Option<String>,
    clear_copied: Debounce<Self>,
    _subscriptions: Vec<Subscription>,
}

impl OpsPanel {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let connections = Connections::shared(cx);
        let runs = RunList::shared(cx);
        let log = Shared::<OpLog>::try_get(cx);
        let placeholder = t(cx, common::ACTION_FILTER_LABEL, &[]);
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let mut subscriptions = vec![
            cx.observe(&runs, |this, _, cx| this.logged(cx)),
            cx.observe(&connections, |this: &mut Self, _, cx| {
                this.stale = true;
                cx.notify();
            }),
            cx.subscribe(&filter, |this: &mut Self, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = input.read(cx).value().to_string();
                    this.edit(cx, |log| log.filter_text = value);
                }
            }),
        ];
        if let Some(log) = &log {
            subscriptions.push(cx.observe(log, |this, _, cx| this.logged(cx)));
        }
        let mut this = Self {
            log,
            connections,
            runs,
            tabs: win.stores.tabs.clone(),
            mode: win.stores.mode.clone(),
            filter,
            expanded: HashSet::new(),
            items: Rc::default(),
            records: Rc::default(),
            stale: true,
            list: ListState::new(0, ListAlignment::Top, px(scale::LIST_OVERDRAW)),
            active: None,
            picked: false,
            focus: cx.focus_handle(),
            width: 0.0,
            gutter: false,
            menu: None,
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
            copied: None,
            clear_copied: Debounce::new(Duration::from_millis(1500)),
            _subscriptions: subscriptions,
        };
        if Persisted::read(oplog::SHOW_BACKGROUND_KEY, cx) == Some(true) {
            this.edit(cx, |log| log.show_background = true);
        }
        this.logged(cx);
        this
    }

    /// Changes the log's filters and tells every window's panel.
    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut OpLog)) {
        if let Some(log) = &self.log {
            log.update(cx, |log, cx| {
                change(log);
                cx.notify();
            });
        }
    }

    /// Follows the log: elapsed times tick while something runs, and drawn details are measured
    /// again.
    fn logged(&mut self, cx: &mut Context<Self>) {
        let running = self.running_count(cx) > 0;
        if !running {
            self.tick = None;
        } else if self.tick.is_none() {
            self.tick = Some(Interval::new(
                std::time::Duration::from_secs(1),
                cx,
                |_: &mut Self, cx| cx.notify(),
            ));
        }
        self.stale = true;
        for (at, item) in self.items.iter().enumerate() {
            if item.detail {
                self.list.splice(at..at + 1, 1);
            }
        }
        cx.notify();
    }

    /// Live ops and script runs.
    fn running_count(&self, cx: &gpui::App) -> usize {
        let ops = self
            .log
            .as_ref()
            .map_or(0, |log| log.read(cx).running_count());
        let runs = self.runs.read(cx).runs(cx).filter(|r| is_live(r)).count();
        ops + runs
    }

    /// The script runs the toolbar's filters let through, newest first. Facets name modules of
    /// the op log only.
    fn run_records(&self, cx: &gpui::App) -> Vec<Record> {
        let Some(log) = &self.log else {
            return Vec::new();
        };
        let log = log.read(cx);
        self.runs
            .read(cx)
            .newest_first(cx)
            .iter()
            .filter(|run| run.started_at.unwrap_or(run.created_at) >= log.cleared_at)
            .filter_map(|run| {
                let record = runs::record(run, cx);
                let extra = format!("{} {} {}", run.script_name, run.task_title, run.trigger.0);
                oplog::matches(&record, &log.filter_text, log.status_filter, &extra)
                    .then_some(record)
            })
            .collect()
    }

    /// The records the filters let through, as the list's items.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        let Some(log) = self.log.clone() else { return };
        let connections = self.connections.read(cx);
        let mut records: Vec<Record> = {
            let log = log.read(cx);
            log.visible(|record| {
                let id = record.connection_id.as_deref().unwrap_or_default();
                let name = words::connection_name(id, connections).unwrap_or_default();
                oplog::search_text(record, &name)
            })
            .into_iter()
            .cloned()
            .collect()
        };
        let autos = self.run_records(cx);
        if !autos.is_empty() {
            records.extend(autos);
            // Oldest first, as the log holds them.
            records.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        }
        let refs: Vec<&Record> = records.iter().collect();
        let mut items = Vec::new();
        for row in tree::order(&refs) {
            let id = records[row.at].id.clone();
            let open = self.expanded.contains(&id);
            items.push(Item {
                id: id.clone(),
                row,
                detail: false,
            });
            if open {
                items.push(Item {
                    id,
                    row,
                    detail: true,
                });
            }
        }
        // Keeps the scroll: only the span that changed is measured again.
        let same = |a: &Item, b: &Item| a.id == b.id && a.detail == b.detail;
        let old = &self.items;
        let head = old
            .iter()
            .zip(&items)
            .take_while(|(a, b)| same(a, b))
            .count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(items[head..].iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        if head + tail < old.len() || head + tail < items.len() {
            self.list
                .splice(head..old.len() - tail, items.len() - head - tail);
        }
        self.items = Rc::new(items);
        self.records = Rc::new(records);
        if !self
            .active
            .as_ref()
            .is_some_and(|a| self.items.iter().any(|i| &i.id == a))
        {
            self.active = self.items.first().map(|i| i.id.clone());
        }
    }

    fn set_expanded(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        if open {
            self.expanded.insert(id.to_owned());
        } else {
            self.expanded.remove(id);
        }
        self.stale = true;
        cx.notify();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        let open = !self.expanded.contains(id);
        self.set_expanded(id, open, cx);
    }

    fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(id.to_owned());
        self.picked = true;
        window.focus(&self.focus, cx);
        if let Some(at) = self.items.iter().position(|i| i.id == id) {
            self.list.scroll_to_reveal_item(at);
        }
        cx.notify();
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<&Item> = self.items.iter().filter(|i| !i.detail).collect();
        let at = self
            .active
            .as_ref()
            .and_then(|a| rows.iter().position(|i| &i.id == a));
        let Some(at) = at else { return };
        let id = rows[at].id.clone();
        let key = event.keystroke.key.as_str();
        if key == "f10" && event.keystroke.modifiers.shift {
            // The list counts the open rows' bodies too.
            let below = self
                .items
                .iter()
                .position(|i| i.id == id && !i.detail)
                .and_then(|item| self.list.bounds_for_item(item))
                .map(|b| b.bottom_left())
                .unwrap_or_default();
            self.open_menu(Some(id), below, cx);
            cx.stop_propagation();
            return;
        }
        // A button inside an open row takes these keys itself.
        if matches!(key, "enter" | "space") && self.focus.is_focused(window) {
            self.toggle(&id, cx);
            cx.stop_propagation();
            return;
        }
        if key == "up" && at == 0 {
            let focus = self.filter.focus_handle(cx);
            window.focus(&focus, cx);
            cx.stop_propagation();
            return;
        }
        let nav: Vec<kira_ui::list::NavRow> = rows
            .iter()
            .map(|i| kira_ui::list::NavRow {
                disabled: false,
                depth: i.row.depth,
                has_children: true,
                expanded: self.expanded.contains(&i.id),
            })
            .collect();
        let ids: Vec<String> = rows.iter().map(|i| i.id.clone()).collect();
        match kira_ui::list::navigate(&nav, Some(at), key, true) {
            kira_ui::list::NavAction::Move(to) => self.select(&ids[to], window, cx),
            kira_ui::list::NavAction::Expand(to) => self.set_expanded(&ids[to], true, cx),
            kira_ui::list::NavAction::Collapse(to) => self.set_expanded(&ids[to], false, cx),
            kira_ui::list::NavAction::None => return,
        }
        cx.stop_propagation();
    }

    /// Copies a row's command and shows the check on its button for a moment.
    fn copy_command(&mut self, id: String, command: String, cx: &mut Context<Self>) {
        self.copy(command, workbench::OP_LOG_COPIED_COMMAND_ANNOUNCE, cx);
        self.copied = Some(id);
        self.clear_copied.call(cx, |this, cx| {
            this.copied = None;
            cx.notify();
        });
        cx.notify();
    }

    fn copy(
        &mut self,
        value: String,
        announced: kira_i18n::message::Message,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        let words = t(cx, announced, &[]);
        announce(words, cx);
    }

    fn record(&self, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    /// Activates the tab that ran `record`, in its module.
    fn reveal(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.read(cx).tab(tab_id).cloned() else {
            return;
        };
        let mode = tab.workspace_id.as_deref().unwrap_or("studio");
        let mode = if kira_core::mode::MODES.contains(&mode) {
            mode.to_owned()
        } else {
            "studio".to_owned()
        };
        self.mode.update(cx, |store, cx| store.set_mode(&mode, cx));
        self.tabs.update(cx, |tabs, cx| tabs.activate(&tab.id, cx));
    }

    fn run_of(&self, record: &Record, cx: &gpui::App) -> Option<kira_wire::scriptruns::Run> {
        let id = runs::run_id(record)?;
        self.runs.read(cx).runs(cx).find(|r| r.id == id).cloned()
    }

    /// A smart run or one without a terminal opens its run tab; a script's run, its terminal.
    fn can_open(&self, run: &kira_wire::scriptruns::Run, cx: &gpui::App) -> bool {
        run.state != "skipped"
            && (run.kind == "smart"
                || run.terminal_id.is_empty()
                || self.tabs.read(cx).tab(&run.terminal_id).is_some())
    }

    /// The row menu of `id`: its enabled items are also the expanded row's buttons.
    fn actions(&self, id: &str, cx: &mut Context<Self>) -> Vec<(MenuRow, Action)> {
        let Some(record) = self.record(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut push = |name: &str, label: String, icon: &str, action: Action, enabled: bool| {
            let mut row = MenuRow::new(name.to_owned(), label).disabled(!enabled);
            row.icon = (!icon.is_empty()).then(|| icon.to_owned().into());
            out.push((row, action));
        };
        let command = record.command.clone().unwrap_or_default();
        let error = record.error.clone().unwrap_or_default();
        if words::is_db(record) {
            let tab = record.tab_id.clone().unwrap_or_default();
            let open = self.tabs.read(cx).tab(&tab).is_some();
            push(
                "reveal-tab",
                t(cx, studio::OPERATIONS_MENU_REVEAL_TAB_LABEL, &[]),
                "",
                Action::Reveal(tab),
                open,
            );
            // A truncated command is a prefix, so it does not run again.
            let connection_id = record.connection_id.clone().unwrap_or_default();
            let rerunnable = !command.is_empty()
                && !record.command_truncated
                && record.kind != "preconnect"
                && self.connections.read(cx).has_cap(&connection_id, "sql");
            push(
                "re-run",
                t(cx, studio::OPERATIONS_MENU_RERUN_LABEL, &[]),
                "play",
                Action::Rerun {
                    connection_id,
                    path: record.path.clone().unwrap_or_default(),
                    command: command.clone(),
                },
                rerunnable,
            );
        }
        let has_command = !command.is_empty();
        push(
            "copy-command",
            t(cx, common::COPY_COMMAND_LABEL, &[]),
            "copy",
            Action::Copy(command, workbench::OP_LOG_COPIED_COMMAND_ANNOUNCE),
            has_command,
        );
        let has_error = !error.is_empty();
        push(
            "copy-error",
            t(cx, workbench::OP_LOG_COPY_ERROR_LABEL, &[]),
            "copy",
            Action::Copy(error, workbench::OP_LOG_COPIED_ERROR_ANNOUNCE),
            has_error,
        );
        let details = words::details(record, self.connections.read(cx), &self.tr, cx);
        push(
            "copy-details",
            t(cx, workbench::OP_LOG_COPY_DETAILS_LABEL, &[]),
            "copy",
            Action::Copy(details, workbench::OP_LOG_COPIED_DETAILS_ANNOUNCE),
            true,
        );
        let run = self.run_of(record, cx);
        push(
            "cancel",
            words::cancel_label(record, cx),
            "debug-stop",
            match &run {
                Some(run) => Action::Run(run.id.clone(), RunVerb::Stop),
                None => Action::Cancel(record.id.clone()),
            },
            record.status == "running" && record.cancellable,
        );
        if let Some(run) = run {
            let ended = !is_live(&run);
            push(
                "copy-for-agent",
                t(cx, common::COPY_FOR_AGENT_LABEL, &[]),
                "copy",
                Action::Copy(
                    run_report(&run, "", cx),
                    automations::RUN_REPORT_COPIED_ANNOUNCE,
                ),
                ended,
            );
            push(
                "open-run",
                t(cx, automations::OPS_OPEN_RUN_LABEL, &[]),
                "",
                Action::Open(run.id.clone()),
                self.can_open(&run, cx),
            );
            push(
                "resume-run",
                t(cx, common::ACTION_RESUME_LABEL, &[]),
                "",
                Action::Run(run.id.clone(), RunVerb::Resume),
                ended && run.resumable,
            );
            push(
                "run-again",
                t(cx, automations::RUN_AGAIN_LABEL, &[]),
                "",
                Action::Run(run.id.clone(), RunVerb::Rerun),
                ended && !run.script_id.is_empty(),
            );
        }
        out
    }

    fn run(&mut self, action: Action, window: AnyWindowHandle, cx: &mut Context<Self>) {
        match action {
            Action::Reveal(tab) => self.reveal(&tab, cx),
            Action::Copy(value, announced) => self.copy(value, announced, cx),
            Action::Cancel(id) => oplog::cancel(&id, cx),
            Action::Run(run_id, verb) => {
                Actions::run(RunAction { run_id, verb }, window, cx);
            }
            Action::Open(run_id) => self.open_run(run_id, window, cx),
            Action::Rerun {
                connection_id,
                path,
                command,
            } => {
                let action = RerunStatements {
                    connection_id,
                    path,
                    command,
                };
                Actions::run(action, window, cx);
            }
        }
    }

    fn open_run(&mut self, run_id: String, window: AnyWindowHandle, cx: &mut Context<Self>) {
        let Some(run) = self
            .runs
            .read(cx)
            .runs(cx)
            .find(|r| r.id == run_id)
            .cloned()
        else {
            return;
        };
        if run.kind != "smart" && !run.terminal_id.is_empty() {
            self.reveal(&run.terminal_id, cx);
            return;
        }
        let label = run.script_name;
        Actions::run(OpenRun { run_id, label }, window, cx);
    }

    fn open_menu(&mut self, row: Option<String>, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu = Some(Menu { at, row });
        cx.notify();
    }

    fn row_entries(&self, id: &str, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        for (row, action) in self.actions(id, cx) {
            if matches!(row.id.as_ref(), "cancel" | "copy-command") {
                entries.push(MenuEntry::Separator);
            }
            let run = cx.listener(move |this: &mut Self, (), window, cx| {
                this.run(action.clone(), window.window_handle(), cx);
            });
            entries.push(MenuEntry::item(row, move |window, cx| run(&(), window, cx)));
        }
        entries
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }
}

#[derive(Clone)]
enum Action {
    Reveal(String),
    Copy(String, kira_i18n::message::Message),
    Cancel(String),
    Run(String, RunVerb),
    Open(String),
    Rerun {
        connection_id: String,
        path: String,
        command: String,
    },
}
