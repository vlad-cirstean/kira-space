//! The search bar over a loaded page, its chunked scan and the filtered row view. The data grid and
//! the console results both host it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Subscription,
    Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_grid::{GridView, Pos, Selection};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_studio::page::TabularPage;
use kira_studio::search::{Query, Scan};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::panel::{FindLabels, FindOption, FindOptions, find_bar};
use kira_ui::timer::Interval;
use kira_ui::{mark, text};

use crate::grid::privacy::Masks;
use crate::view::{counted, say, say_with};

/// The three reads of a `find: Find` and a `grid: Entity<GridView>` field.
macro_rules! find_fields {
    () => {
        fn find(&self) -> &crate::find::Find {
            &self.find
        }

        fn find_mut(&mut self) -> &mut crate::find::Find {
            &mut self.find
        }

        fn find_grid(&self) -> gpui::Entity<kira_grid::GridView> {
            self.grid.clone()
        }
    };
}
pub(crate) use find_fields;

/// A view that shows one page in a grid and searches it.
pub(crate) trait FindHost: Sized + 'static {
    /// Ahead of the bar's test ids.
    const PREFIX: &'static str;

    fn find(&self) -> &Find;
    fn find_mut(&mut self) -> &mut Find;
    fn find_grid(&self) -> Entity<GridView>;
    fn find_page(&self) -> Option<&TabularPage>;

    /// The preview's masks: what is drawn is what is searched.
    fn find_masks(&self) -> Option<&Masks> {
        None
    }

    fn find_masked(&self) -> bool {
        false
    }

    /// The display position of a page cell.
    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)>;

    /// Draws the grid again after the marks or the filtered rows changed. `keep` holds the
    /// selection on its records.
    fn find_redraw(&mut self, keep: bool, cx: &mut Context<Self>);
}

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
    pub(crate) fn new<H: FindHost>(window: &mut Window, cx: &mut Context<H>) -> Self {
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

    pub(crate) fn subscribe<H: FindHost>(
        &self,
        window: &mut Window,
        cx: &mut Context<H>,
    ) -> Subscription {
        cx.subscribe_in(&self.input, window, |view, input, event, _, cx| {
            // Enter steps through `find_bar`.
            if matches!(event, InputEvent::Change) {
                view.find_mut().query.text = input.read(cx).value().to_string();
                research(view, cx);
            }
        })
    }

    /// The page rows the grid shows, when the search filters them.
    pub(crate) fn filtered(&self) -> Option<Vec<usize>> {
        let scan = self.scan.as_ref().filter(|_| self.filter_rows)?.borrow();
        scan.done.then(|| scan.rows.clone())
    }

    /// The match the bar stands on, as page row and column.
    pub(crate) fn current(&self) -> Option<(usize, usize)> {
        let scan = self.scan.as_ref()?.borrow();
        let found = *scan.matches.get(self.current)?;
        Some((found.row, found.column))
    }
}

pub(crate) fn open<H: FindHost>(view: &mut H, window: &mut Window, cx: &mut Context<H>) {
    view.find_mut().open = true;
    let input = view.find().input.clone();
    input.update(cx, |input, cx| input.focus(window, cx));
    cx.notify();
}

pub(crate) fn close<H: FindHost>(view: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let find = view.find_mut();
    find.open = false;
    find.query = Query::default();
    find.filter_rows = false;
    let input = find.input.clone();
    input.update(cx, |input, cx| input.set_value("", window, cx));
    research(view, cx);
    view.find_grid()
        .update(cx, |grid, cx| grid.focus(window, cx));
}

/// Shows every loaded row again, the search staying open.
pub(crate) fn show_all<H: FindHost>(view: &mut H, cx: &mut Context<H>) {
    view.find_mut().filter_rows = false;
    view.find_redraw(false, cx);
}

fn research<H: FindHost>(view: &mut H, cx: &mut Context<H>) {
    rescan(view, cx);
    view.find_redraw(true, cx);
}

/// Starts the scan of the shown page again; dropping the old task stops it.
pub(crate) fn rescan<H: FindHost>(view: &mut H, cx: &mut Context<H>) {
    let loaded = view.find_page().is_some();
    let find = view.find_mut();
    find.task = None;
    find.scan = None;
    find.current = 0;
    find.error = None;
    if !find.open || !loaded {
        return;
    }
    let scan = match Scan::new(&find.query) {
        Ok(Some(scan)) => Rc::new(RefCell::new(scan)),
        Ok(None) => return,
        Err(error) => {
            find.error = Some(error);
            return;
        }
    };
    find.scan = Some(scan.clone());
    // One chunk a tick, so a frame draws between chunks.
    let pause = Duration::from_millis(1);
    let task = Interval::new(pause, cx, move |view: &mut H, cx| {
        // The rows are gone: the scan would never finish.
        if view.find_page().is_none() {
            let find = view.find_mut();
            find.task = None;
            find.scan = None;
            cx.notify();
            return;
        }
        scan_step(view, &scan);
        if scan.borrow().done {
            view.find_mut().task = None;
            view.find_redraw(true, cx);
            go_to_match(view, cx);
        }
        cx.notify();
    });
    view.find_mut().task = Some(task);
    cx.notify();
}

fn scan_step<H: FindHost>(view: &H, scan: &Rc<RefCell<Scan>>) {
    let Some(page) = view.find_page() else {
        return;
    };
    let masks = view.find_masks();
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
pub(crate) fn current_match<H: FindHost>(view: &H) -> Option<(usize, usize)> {
    let (row, column) = view.find().current()?;
    view.find_position(row, column)
}

fn go_to_match<H: FindHost>(view: &mut H, cx: &mut Context<H>) {
    let Some((row, column)) = current_match(view) else {
        return;
    };
    let at = Pos {
        row: row as u64,
        column,
    };
    view.find_grid().update(cx, |grid, cx| {
        grid.select(Selection::cell(at), cx);
        grid.show_cell(at, cx);
    });
}

fn step_match<H: FindHost>(view: &mut H, by: isize, cx: &mut Context<H>) {
    let count = view
        .find()
        .scan
        .as_ref()
        .map_or(0, |s| s.borrow().matches.len());
    if count == 0 {
        return;
    }
    let find = view.find_mut();
    find.current = (find.current as isize + by).rem_euclid(count as isize) as usize;
    view.find_redraw(true, cx);
    go_to_match(view, cx);
}

fn scope_line<H: FindHost>(view: &H, cx: &mut Context<H>) -> String {
    let rows = view.find_page().map_or(0, |page| page.row_count) as i64;
    match view.find().filtered() {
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

pub(crate) fn bar<H: FindHost>(host: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if !host.find().open {
        return None;
    }
    let testid = format!("{}search", H::PREFIX);
    let id = |name: &str| format!("{testid}-{name}");
    let view = cx.entity();
    let press = |run: fn(&mut H, &mut Window, &mut Context<H>)| {
        let view = view.clone();
        move |window: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |view, cx| run(view, window, cx));
        }
    };
    let (total, held, scanning) = host.find().scan.as_ref().map_or((0, 0, false), |scan| {
        let scan = scan.borrow();
        (scan.total, scan.matches.len(), !scan.done)
    });
    let count = if total == 0 {
        "0/0".to_owned()
    } else {
        let args = [
            ("position", Arg::from((host.find().current + 1).to_string())),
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
    let labels = FindLabels::new(
        say(common::ACTION_PREVIOUS_MATCH_LABEL, cx),
        say(common::ACTION_NEXT_MATCH_LABEL, cx),
        say(common::ACTION_CLOSE_LABEL, cx),
    )
    .toggles(
        say(workbench::SEARCH_MATCH_CASE_LABEL, cx),
        say(workbench::SEARCH_WHOLE_WORD_LABEL, cx),
        say(workbench::SEARCH_REGEX_LABEL, cx),
    );
    let query = host.find().query.clone();
    let options = FindOptions {
        match_case: query.match_case,
        whole_word: query.whole_word,
        regex: query.regex,
    };
    let tooltip = say(studio::SEARCH_FILTER_ROWS_TOOLTIP, cx);
    let filter_rows = action_button(id("filter-rows"))
        .icon("filter")
        .variant(ButtonVariant::Toolbar)
        .pressed(host.find().filter_rows)
        .tooltip(kira_ui::overlay::tooltip_card(tooltip))
        .on_press(press(|view, _, cx| {
            view.find_mut().filter_rows ^= true;
            view.find_redraw(false, cx);
        }));
    let toggled = view.clone();
    let mut bar = find_bar(testid.clone(), &host.find().input, count, labels)
        .options(options, move |option, _, cx| {
            toggled.update(cx, |view, cx| {
                let query = &mut view.find_mut().query;
                match option {
                    FindOption::MatchCase => query.match_case ^= true,
                    FindOption::WholeWord => query.whole_word ^= true,
                    FindOption::Regex => query.regex ^= true,
                }
                research(view, cx);
            });
        })
        .invalid(host.find().error.is_some())
        .no_matches(held == 0)
        .on_previous(press(|view, _, cx| step_match(view, -1, cx)))
        .on_next(press(|view, _, cx| step_match(view, 1, cx)))
        .on_close(press(close))
        .child(filter_rows)
        .child(mark(id("scope"), div().child(text(scope_line(host, cx)))));
    if scanning {
        let found = counted(studio::SEARCH_SCANNING_LOADING, total as i64, cx);
        bar = bar.child(text(found));
    }
    if total > held {
        let args = [("count", Arg::from(held as i64))];
        let label = say_with(studio::SEARCH_CAPPED_STATUS, &args, cx);
        bar = bar.child(mark(id("capped"), div().child(text(label))));
    }
    if host.find_masked() {
        let note = say(studio::SEARCH_MASK_NOTE_STATUS, cx);
        bar = bar.child(mark(id("mask-note"), div().child(text(note))));
    }
    if let Some(error) = &host.find().error {
        bar = bar.child(mark(id("error"), div().child(text(error.clone()))));
    }
    Some(bar.into_any_element())
}
