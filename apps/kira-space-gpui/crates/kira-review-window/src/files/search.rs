//! Content search of the worktree: the query, its options and the matches as they stream in.

use kira_ui::overlay::DelayedTooltip as _;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, HighlightStyle,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::tabs::repo::Reveal;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space, workbench};
use kira_query::client;
use kira_query::hub;
use kira_review::file_view::byte_at;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::search_field;
use kira_ui::icon::{file_icon, icon};
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::{colours, lengths};
use kira_wire::adewire::BranchArgs;
use kira_wire::bridge::{
    ADE_TASK_SERVICE_TASK_FILES_CANCEL_SEARCH, ADE_TASK_SERVICE_TASK_FILES_SEARCH,
    AdeTaskFilesSearchArgs, CodeSearchEvent,
};
use kira_wire::channels::CODE_SEARCH;
use kira_wire::filesearch::{FileMatches, Match, Stats};

const PREFIX: &str = "ade-files-search";

pub(super) enum SearchEvent {
    /// Show this file with these columns selected.
    Open {
        path: String,
        at: Reveal,
    },
    Menu {
        path: String,
        at: Point<Pixels>,
    },
}

#[derive(Clone, Copy, Default)]
struct Options {
    regex: bool,
    case_sensitive: bool,
    whole_word: bool,
}

#[derive(Clone, Copy)]
enum Row {
    File(usize),
    Match(usize, usize),
}

#[derive(Clone)]
struct Built {
    rows: Rc<Vec<Row>>,
    list: Rc<Vec<ListRow>>,
    files: Rc<Vec<Rc<FileMatches>>>,
    collapsed: Rc<HashSet<String>>,
}

pub(super) struct Search {
    branch_id: String,
    window_key: String,
    input: Entity<InputState>,
    options: Options,
    /// Set by the start's reply, cleared by the last batch.
    search_id: Option<String>,
    running: bool,
    /// Which start a reply belongs to; an older one is dropped.
    generation: u64,
    starting: usize,
    /// Batches that overtook their start's reply.
    early: Vec<CodeSearchEvent>,
    /// Each group shared with the rows drawn from it, so a batch copies no match.
    files: Vec<Rc<FileMatches>>,
    /// The rows of `files`, rebuilt after a batch or a fold.
    built: Option<Built>,
    collapsed: HashSet<String>,
    stats: Option<Stats>,
    error: Option<SharedString>,
    selected: Option<SharedString>,
    handle: ListHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchEvent> for Search {}

/// Workers answer out of order: each group goes to its place by path, replacing its own.
fn insert_by_path(files: &mut Vec<Rc<FileMatches>>, group: FileMatches) {
    match files.binary_search_by(|held| held.path.cmp(&group.path)) {
        Ok(at) => files[at] = Rc::new(group),
        Err(at) => files.insert(at, Rc::new(group)),
    }
}

fn match_range(found: &Match) -> Range<usize> {
    let start = byte_at(&found.preview, found.preview_match_start);
    start..byte_at(&found.preview, found.preview_match_end).max(start)
}

impl Search {
    pub(super) fn new(
        branch_id: String,
        window_key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let me = cx.weak_entity();
        let subscriptions = vec![
            cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.start(cx);
                }
            }),
            hub::subscribe(CODE_SEARCH, cx, move |push, cx| {
                if let Ok(event) = push.payload {
                    me.update(cx, |this, cx| this.take(event, cx)).ok();
                }
            }),
        ];
        Self {
            branch_id,
            window_key,
            input,
            options: Options::default(),
            search_id: None,
            running: false,
            generation: 0,
            starting: 0,
            early: Vec::new(),
            files: Vec::new(),
            built: None,
            collapsed: HashSet::new(),
            stats: None,
            error: None,
            selected: None,
            handle: ListHandle::default(),
            _subscriptions: subscriptions,
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().to_string();
        if query.trim().is_empty() {
            return;
        }
        self.files.clear();
        self.built = None;
        self.collapsed.clear();
        self.stats = None;
        self.error = None;
        self.running = true;
        self.search_id = None;
        self.generation += 1;
        self.starting += 1;
        let generation = self.generation;
        let args = AdeTaskFilesSearchArgs {
            branch_id: self.branch_id.clone(),
            window_key: self.window_key.clone(),
            query,
            regex: self.options.regex,
            case_sensitive: self.options.case_sensitive,
            whole_word: self.options.whole_word,
        };
        let call = client::call(ADE_TASK_SERVICE_TASK_FILES_SEARCH, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.starting -= 1;
                if generation == this.generation {
                    match answer {
                        Ok(handle) => this.search_id = Some(handle.search_id),
                        Err(error) => {
                            this.running = false;
                            this.error = Some(error.to_string().into());
                        }
                    }
                }
                for event in std::mem::take(&mut this.early) {
                    this.take(event, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn take(&mut self, event: CodeSearchEvent, cx: &mut Context<Self>) {
        if self.search_id.as_deref() != Some(event.search_id.as_str()) {
            // A superseded search's late batch is dropped.
            if self.starting > 0 {
                self.early.push(event);
            }
            return;
        }
        if !event.files.is_empty() {
            for group in event.files {
                insert_by_path(&mut self.files, group);
            }
            self.built = None;
        }
        if event.done {
            self.running = false;
            self.stats = event.stats;
            self.error = event.error.map(|error| error.message.into());
            self.search_id = None;
        }
        cx.notify();
    }

    /// The terminal batch the run still owes clears `running`.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        let args = BranchArgs {
            branch_id: self.branch_id.clone(),
        };
        let call = client::call(ADE_TASK_SERVICE_TASK_FILES_CANCEL_SEARCH, (args,), cx);
        cx.background_executor().spawn(call.wait()).detach();
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (at, group) in self.files.iter().enumerate() {
            rows.push(Row::File(at));
            if !self.collapsed.contains(&group.path) {
                rows.extend((0..group.matches.len()).map(|n| Row::Match(at, n)));
            }
        }
        rows
    }

    fn key(&self, row: Row) -> SharedString {
        match row {
            Row::File(at) => format!("file:{}", self.files[at].path).into(),
            Row::Match(at, n) => format!("match:{}:{n}", self.files[at].path).into(),
        }
    }

    fn built(&mut self) -> Built {
        if let Some(built) = &self.built {
            return built.clone();
        }
        let rows = self.rows();
        let list = rows.iter().map(|row| {
            let mark = match row {
                Row::File(_) => "ade-files-search-file-row",
                Row::Match(..) => "ade-files-search-row",
            };
            ListRow::new(self.key(*row), mark)
        });
        let built = Built {
            list: Rc::new(list.collect()),
            rows: Rc::new(rows),
            files: Rc::new(self.files.clone()),
            collapsed: Rc::new(self.collapsed.clone()),
        };
        self.built = Some(built.clone());
        built
    }

    fn toggle(&mut self, path: &str) {
        self.built = None;
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_owned());
        }
    }

    /// A click or Space: a header folds, a match opens. `enter` is the open gesture, which a
    /// double click also raises after its two clicks.
    fn activate(&mut self, row: Row, enter: bool, keyboard: bool, cx: &mut Context<Self>) {
        self.selected = Some(self.key(row));
        match row {
            Row::File(at) => {
                if !enter || keyboard {
                    let path = self.files[at].path.clone();
                    self.toggle(&path);
                }
            }
            Row::Match(at, n) => {
                let group = &self.files[at];
                let found = &group.matches[n];
                let at = Reveal {
                    line: found.line,
                    column: Some(found.column),
                    end_column: Some(found.end_column),
                };
                let path = group.path.clone();
                cx.emit(SearchEvent::Open { path, at });
            }
        }
        cx.notify();
    }

    fn status_line(&self, cx: &App) -> Option<String> {
        if self.running {
            return Some(t(cx, common::SEARCHING_LOADING, &[]));
        }
        let stats = self.stats.as_ref()?;
        let files = t(
            cx,
            common::FILE_COUNT_LABEL,
            &[("count", Arg::Count(stats.files_matched))],
        );
        let mut line = t(
            cx,
            space::ADE_FILES_SEARCH_SUMMARY_STATUS,
            &[
                ("count", Arg::Count(stats.matches)),
                ("files", files.into()),
            ],
        );
        if stats.truncated {
            line = t(
                cx,
                space::ADE_FILES_SEARCH_STOPPED_STATUS,
                &[("summary", line.into())],
            );
        }
        if stats.files_skipped > 0 {
            let skipped = t(
                cx,
                common::FILES_SKIPPED_LABEL,
                &[("count", Arg::Count(stats.files_skipped))],
            );
            line = t(
                cx,
                common::DASH_PAIR_LABEL,
                &[("first", line.into()), ("second", skipped.into())],
            );
        }
        Some(line)
    }

    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let option = |id: &'static str, glyph, label, on: bool, flip: fn(&mut Options)| {
            let press = cx.listener(move |this: &mut Self, (): &(), _, cx| {
                flip(&mut this.options);
                cx.notify();
            });
            let label = SharedString::from(t(cx, label, &[]));
            action_button(format!("{PREFIX}-{id}"))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::IconSm)
                .icon(glyph)
                .pressed(on)
                .tooltip(tooltip_card(label.clone()))
                .name(label)
                .on_press(move |window, cx| press(&(), window, cx))
        };
        let options = [
            option(
                "case",
                "case-sensitive",
                workbench::SEARCH_MATCH_CASE_LABEL,
                self.options.case_sensitive,
                |o| o.case_sensitive ^= true,
            ),
            option(
                "whole-word",
                "whole-word",
                workbench::SEARCH_WHOLE_WORD_LABEL,
                self.options.whole_word,
                |o| o.whole_word ^= true,
            ),
            option(
                "regex",
                "regex",
                workbench::SEARCH_REGEX_LABEL,
                self.options.regex,
                |o| o.regex ^= true,
            ),
        ];
        let (id, glyph, label) = if self.running {
            ("stop", "debug-stop", common::ACTION_STOP_LABEL)
        } else {
            ("run", "search", common::ACTION_SEARCH_LABEL)
        };
        let running = self.running;
        let press = cx.listener(move |this, (): &(), _, cx| {
            if running {
                this.cancel(cx);
            } else {
                this.start(cx);
            }
        });
        let label = SharedString::from(t(cx, label, &[]));
        let run = action_button(format!("{PREFIX}-{id}"))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::IconSm)
            .icon(glyph)
            .tooltip(tooltip_card(label.clone()))
            .name(label)
            .on_press(move |window, cx| press(&(), window, cx));
        let field = search_field(
            "ade-files-search-input",
            &self.input,
            t(cx, common::ACTION_SEARCH_LABEL, &[]),
            t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
        );
        div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .p(px(lengths::S_2))
            .child(div().flex_1().min_w_0().child(field))
            .children(options)
            .child(run)
    }

    fn results(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Built {
            rows,
            list: list_rows,
            files,
            collapsed,
        } = self.built();
        let selected = self.selected.clone();
        let (drawn, stops) = (rows.clone(), self.handle.clone());
        let keys = list_rows.clone();
        let list = virtual_list(
            PREFIX,
            list_rows.clone(),
            px(lengths::ROW_HEIGHT),
            move |at, _, cx| {
                let key = &keys[at.index].key;
                let focus = stops.row_focus(key, at.active, cx);
                let chosen = selected.as_ref() == Some(key);
                let body = div()
                    .flex()
                    .items_center()
                    .size_full()
                    .gap(px(lengths::S_2))
                    .track_focus(&focus)
                    .when(chosen, |el| el.bg(colours::SELECT.hsla()));
                let marked = match drawn[at.index] {
                    Row::File(file) => {
                        let group = &files[file];
                        let tip = t(cx, space::ADE_FILES_SEARCH_TRUNCATED_TOOLTIP, &[]);
                        file_row(group, !collapsed.contains(&group.path), tip, body)
                    }
                    Row::Match(file, n) => match_row(&files[file], n, body),
                };
                marked
                    .selected(chosen)
                    .focused(at.active && at.focused)
                    .focus(&focus)
                    .into_any_element()
            },
        )
        .handle(&self.handle);
        let me = cx.weak_entity();
        let select = {
            let (me, rows) = (me.clone(), rows.clone());
            move |at: usize, window: &mut Window, cx: &mut App| {
                let keyboard = window.last_input_was_keyboard();
                me.update(cx, |this, cx| this.activate(rows[at], false, keyboard, cx))
                    .ok();
            }
        };
        let open = {
            let (me, rows) = (me.clone(), rows.clone());
            move |at: usize, window: &mut Window, cx: &mut App| {
                let keyboard = window.last_input_was_keyboard();
                me.update(cx, |this, cx| this.activate(rows[at], true, keyboard, cx))
                    .ok();
            }
        };
        let moved = {
            let (me, rows) = (me.clone(), rows.clone());
            move |at: usize, _: &mut Window, cx: &mut App| {
                me.update(cx, |this, cx| {
                    this.selected = Some(this.key(rows[at]));
                    cx.notify();
                })
                .ok();
            }
        };
        let menu = move |at: usize, point: Point<Pixels>, _: &mut Window, cx: &mut App| {
            me.update(cx, |this, cx| {
                this.selected = Some(this.key(rows[at]));
                let (Row::File(file) | Row::Match(file, _)) = rows[at];
                let path = this.files[file].path.clone();
                cx.emit(SearchEvent::Menu { path, at: point });
                cx.notify();
            })
            .ok();
        };
        list.on_select(select)
            .on_open(open)
            .on_move(moved)
            .on_menu(menu)
            .into_any_element()
    }
}

fn file_row(
    group: &FileMatches,
    open: bool,
    cut_tip: String,
    body: gpui::Div,
) -> kira_ui::mark::Mark<gpui::Div> {
    let name = group.path.rsplit('/').next().unwrap_or(&group.path);
    let chevron = if open {
        "chevron-down"
    } else {
        "chevron-right"
    };
    let count = text(SharedString::from(group.matches.len().to_string()));
    let cut = group.truncated.then(|| {
        let plus = div()
            .id(SharedString::from(format!("{PREFIX}-cut:{}", group.path)))
            .text_color(colours::FG_MUTED.hsla())
            .delayed_tooltip(kira_ui::overlay::tooltip(cut_tip, None))
            .child(text("+"));
        mark("ade-files-search-cut", plus)
    });
    let row = body
        .pl(px(lengths::S_3))
        .pr(px(lengths::S_3))
        .child(icon(chevron))
        .child(file_icon(group.path.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(SharedString::from(name.to_owned()))),
        )
        .child(mark(
            "ade-files-search-count",
            div().text_color(colours::FG_MUTED.hsla()).child(count),
        ))
        .children(cut);
    mark("ade-files-search-file-row", row).data("path", group.path.clone())
}

fn match_row(group: &FileMatches, n: usize, body: gpui::Div) -> kira_ui::mark::Mark<gpui::Div> {
    let found = &group.matches[n];
    let at = format!("{}:{}", found.line, found.column);
    let style = HighlightStyle {
        background_color: Some(colours::SELECT.hsla()),
        ..HighlightStyle::default()
    };
    let preview =
        text(SharedString::from(found.preview.clone())).highlights([(match_range(found), style)]);
    let row = body
        .pl(px(lengths::S_3 + lengths::ICON_BOX))
        .pr(px(lengths::S_3))
        .child(
            div()
                .flex_none()
                .min_w(px(40.0))
                .text_color(colours::FG_MUTED.hsla())
                .child(text(SharedString::from(at))),
        )
        .child(div().min_w_0().truncate().child(preview));
    mark("ade-files-search-row", row)
        .data("path", group.path.clone())
        .data("line", found.line.to_string())
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let strip = if let Some(error) = &self.error {
            Some(("ade-files-search-error", AlertVariant::Error, error.clone()))
        } else {
            self.status_line(cx)
                .map(|line| ("ade-files-search-status", AlertVariant::Info, line.into()))
        };
        let strip = strip.map(|(id, variant, message)| {
            mark(
                id,
                div().child(alert(variant).strip(true).child(text(message))),
            )
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.bar(cx))
            .children(strip)
            .child(div().flex_1().min_h_0().child(self.results(cx)))
    }
}
