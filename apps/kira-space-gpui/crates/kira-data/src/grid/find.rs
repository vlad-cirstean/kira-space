//! The search bar over the loaded page, its chunked scan and the filtered row view.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_grid::{Pos, Selection};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::search::{Query, Scan};
use kira_ui::controls::{ActionButton, ButtonVariant, action_button, empty_state};
use kira_ui::forms::form_input;
use kira_ui::timer::Interval;
use kira_ui::{mark, text};

use super::DataView;
use crate::view::{counted, say, say_with};

pub(crate) struct Find {
    pub(crate) open: bool,
    input: Entity<InputState>,
    query: Query,
    filter_rows: bool,
    pub(crate) scan: Option<Rc<RefCell<Scan>>>,
    /// Index into the scan's matches.
    current: usize,
    error: Option<String>,
    task: Option<Interval>,
}

impl Find {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<DataView>) -> Self {
        Self {
            open: false,
            input: cx.new(|cx| InputState::new(window, cx)),
            query: Query::default(),
            filter_rows: false,
            scan: None,
            current: 0,
            error: None,
            task: None,
        }
    }

    pub(crate) fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<DataView>,
    ) -> Subscription {
        cx.subscribe_in(
            &self.input,
            window,
            |view, input, event, _, cx| match event {
                InputEvent::Change => {
                    view.find.query.text = input.read(cx).value().to_string();
                    view.research(cx);
                }
                InputEvent::PressEnter { secondary, .. } => {
                    view.step_match(if *secondary { -1 } else { 1 }, cx);
                }
                _ => {}
            },
        )
    }

    /// The page rows the grid shows, when the search filters them.
    pub(crate) fn filtered(&self) -> Option<Vec<usize>> {
        let scan = self.scan.as_ref().filter(|_| self.filter_rows)?.borrow();
        scan.done.then(|| scan.rows.clone())
    }
}

impl DataView {
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = true;
        self.find
            .input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.open = false;
        self.find.query = Query::default();
        self.find.filter_rows = false;
        self.find
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.research(cx);
        self.grid.update(cx, |grid, cx| grid.focus(window, cx));
    }

    /// Covers the grid when the search filters every loaded row away.
    pub(super) fn no_matches(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let none = self.shown.as_ref().is_some_and(|rows| rows.is_empty())
            && self.pending.inserts().is_empty();
        if !none {
            return None;
        }
        let view = cx.entity().downgrade();
        let show_all = action_button("grid-show-all-rows")
            .label(say(studio::SEARCH_SHOW_ALL_ROWS_LABEL, cx))
            .variant(ButtonVariant::Dialog)
            .on_press(move |_, cx| {
                view.update(cx, |view, cx| {
                    view.find.filter_rows = false;
                    view.redraw(false, cx);
                })
                .ok();
            });
        let panel = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
            .icon("table")
            .child(show_all);
        let note = div().absolute().inset_0().child(panel);
        Some(mark("grid-no-matching-rows", note).into_any_element())
    }

    fn research(&mut self, cx: &mut Context<Self>) {
        self.rescan(cx);
        self.redraw(true, cx);
    }

    /// Starts the scan of the shown page again; dropping the old task stops it.
    pub(super) fn rescan(&mut self, cx: &mut Context<Self>) {
        self.find.task = None;
        self.find.scan = None;
        self.find.current = 0;
        self.find.error = None;
        if !self.find.open || self.rows.is_none() {
            return;
        }
        let scan = match Scan::new(&self.find.query) {
            Ok(Some(scan)) => Rc::new(RefCell::new(scan)),
            Ok(None) => return,
            Err(error) => {
                self.find.error = Some(error);
                return;
            }
        };
        self.find.scan = Some(scan.clone());
        // One chunk a tick, so a frame draws between chunks.
        let pause = Duration::from_millis(1);
        self.find.task = Some(Interval::new(pause, cx, move |view, cx| {
            view.scan_step(&scan);
            if scan.borrow().done {
                view.find.task = None;
                view.redraw(true, cx);
                view.go_to_match(cx);
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn scan_step(&self, scan: &Rc<RefCell<Scan>>) {
        let Some(rows) = &self.rows else {
            return;
        };
        let page = rows.page();
        let masks = self.privacy.masks.as_ref();
        scan.borrow_mut().step(page, |row, column| {
            let chunk = page.chunks.get(column)?;
            if chunk.is_null(row) {
                return None;
            }
            let value = chunk.text(row);
            let name = &page.columns.get(column)?.name;
            // Under the preview the mask is what is searched.
            let masked = masks.and_then(|m| m.apply(name, &value));
            Some(masked.unwrap_or_else(|| value.into_owned()))
        });
    }

    /// The display position of the current match.
    pub(super) fn current_match(&self) -> Option<(usize, usize)> {
        let scan = self.find.scan.as_ref()?.borrow();
        let found = *scan.matches.get(self.find.current)?;
        let column = self.order().iter().position(|&c| c == found.column)?;
        let row = self.display_row(found.row)?;
        Some((row, column))
    }

    fn go_to_match(&mut self, cx: &mut Context<Self>) {
        let Some((row, column)) = self.current_match() else {
            return;
        };
        let at = Pos {
            row: row as u64,
            column,
        };
        self.grid.update(cx, |grid, cx| {
            grid.select(Selection::cell(at), cx);
            grid.show_cell(at, cx);
        });
    }

    fn step_match(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self
            .find
            .scan
            .as_ref()
            .map_or(0, |s| s.borrow().matches.len());
        if count == 0 {
            return;
        }
        let at = self.find.current as isize + by;
        self.find.current = at.rem_euclid(count as isize) as usize;
        self.redraw(true, cx);
        self.go_to_match(cx);
    }

    fn search_toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        flip: fn(&mut Query),
        cx: &mut Context<Self>,
    ) -> ActionButton {
        let view = cx.entity();
        action_button(id)
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .pressed(on)
            .on_press(move |_, cx| {
                view.update(cx, |view, cx| {
                    flip(&mut view.find.query);
                    view.research(cx);
                });
            })
    }

    fn scope_line(&self, cx: &mut Context<Self>) -> String {
        let rows = self.page_rows() as i64;
        match self.find.filtered() {
            Some(shown) => {
                let args = [
                    ("shown", Arg::from(shown.len() as i64)),
                    ("count", Arg::from(rows)),
                ];
                say_with(studio::SEARCH_SCOPE_FILTERED_ROWS_STATUS, &args, cx)
            }
            None => {
                let args = [("count", Arg::from(rows))];
                say_with(studio::SEARCH_SCOPE_ROWS_STATUS, &args, cx)
            }
        }
    }

    pub(super) fn search_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.find.open {
            return None;
        }
        let view = cx.entity();
        let press = |run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |view, cx| run(view, window, cx));
            }
        };
        let (total, held, scanning) = self.find.scan.as_ref().map_or((0, 0, false), |scan| {
            let scan = scan.borrow();
            (scan.total, scan.matches.len(), !scan.done)
        });
        let count = if total == 0 {
            "0/0".to_owned()
        } else {
            let args = [
                ("position", Arg::from((self.find.current + 1).to_string())),
                ("total", Arg::from(total.to_string())),
            ];
            let mut line = say_with(common::MATCH_POSITION_STATUS, &args, cx);
            if total > held {
                line = format!(
                    "{line} {}",
                    counted(studio::SEARCH_CAPPED_STATUS, held as i64, cx)
                );
            }
            line
        };
        let query = self.find.query.clone();
        let case = self.search_toggle(
            "search-match-case",
            "Aa",
            query.match_case,
            |q| q.match_case ^= true,
            cx,
        );
        let word = self.search_toggle(
            "search-whole-word",
            "ab",
            query.whole_word,
            |q| q.whole_word ^= true,
            cx,
        );
        let regex = self.search_toggle("search-regex", ".*", query.regex, |q| q.regex ^= true, cx);
        let tooltip = say(studio::SEARCH_FILTER_ROWS_TOOLTIP, cx);
        let filter_rows = action_button("search-filter-rows")
            .icon("filter")
            .variant(ButtonVariant::Toolbar)
            .pressed(self.find.filter_rows)
            .tooltip(kira_ui::overlay::tooltip_card(tooltip))
            .on_press(press(|view, _, cx| {
                view.find.filter_rows ^= true;
                view.redraw(false, cx);
            }));
        let step = |id: &'static str, icon: &'static str| {
            action_button(id)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .disabled(held == 0)
        };
        let input = div().w(px(240.0));
        let scope = self.scope_line(cx);
        let mut bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(32.0))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close_find(window, cx);
                }
            }))
            .child(input.child(form_input("search-input", &self.find.input)))
            .child(mark("search-count", div().child(text(count))))
            .child(
                step("search-prev", "arrow-up").on_press(press(|view, _, cx| {
                    view.step_match(-1, cx);
                })),
            )
            .child(
                step("search-next", "arrow-down").on_press(press(|view, _, cx| {
                    view.step_match(1, cx);
                })),
            )
            .child(case)
            .child(word)
            .child(regex)
            .child(filter_rows)
            .child(mark("search-scope", div().child(text(scope))));
        if scanning {
            let found = counted(studio::SEARCH_SCANNING_LOADING, total as i64, cx);
            bar = bar.child(text(found));
        }
        if total > held {
            let args = [("count", Arg::from(held as i64))];
            let label = say_with(studio::SEARCH_CAPPED_STATUS, &args, cx);
            bar = bar.child(mark("search-capped", div().child(text(label))));
        }
        if self.privacy.on() {
            let note = say(studio::SEARCH_MASK_NOTE_STATUS, cx);
            bar = bar.child(mark("search-mask-note", div().child(text(note))));
        }
        if let Some(error) = &self.find.error {
            bar = bar.child(mark("search-error", div().child(text(error.clone()))));
        }
        let close = action_button("search-close")
            .icon("close")
            .variant(ButtonVariant::Toolbar)
            .on_press(press(Self::close_find));
        Some(mark("search-bar", bar.child(close)).into_any_element())
    }
}
