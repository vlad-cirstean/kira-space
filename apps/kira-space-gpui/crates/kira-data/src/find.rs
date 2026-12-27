//! The search bar over a loaded page, its chunked scan and the filtered row view. The data grid and
//! the console results both host it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::Styled as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Subscription,
    Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_editor::find_labels;
use kira_grid::{GridView, Pos};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::{KeyValuePage, TabularPage};
use kira_studio::search::{Query, Scan};
use kira_ui::controls::{ButtonVariant, action_button, empty_state, subtle};
use kira_ui::panel::{FindOptions, find_bar};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::timer::Interval;
use kira_ui::{mark, text};

use crate::grid::privacy::Masks;
use crate::view::{counted, say, say_with};

/// What a host with a `find: Find` and a `grid: Entity<GridView>` field has in common.
macro_rules! find_fields {
    () => {
        fn find(&self) -> &crate::find::Find {
            &self.find
        }

        fn find_mut(&mut self) -> &mut crate::find::Find {
            &mut self.find
        }
    };
}
pub(crate) use find_fields;

/// A view that searches the page it shows.
pub(crate) trait FindHost: Sized + 'static {
    /// Ahead of the bar's test ids.
    const PREFIX: &'static str;
    /// The scope line counts documents, not rows.
    const DOCUMENTS: bool = false;

    fn find(&self) -> &Find;
    fn find_mut(&mut self) -> &mut Find;

    /// The rows of the searched page; `None` without one.
    fn find_rows(&self) -> Option<usize>;

    /// The page rows drawn: all of them, or what the search leaves.
    fn drawn_rows(&self) -> Vec<usize> {
        self.find().drawn(self.find_rows().unwrap_or(0))
    }

    /// Scans the next chunk of the page.
    fn find_step(&self, scan: &mut Scan);

    fn find_masked(&self) -> bool {
        false
    }

    /// The display position of a page cell.
    fn find_position(&self, row: usize, column: usize) -> Option<(usize, usize)>;

    /// Brings a display position into view.
    fn find_reveal(&mut self, row: usize, column: usize, cx: &mut Context<Self>);

    /// Where the keyboard goes as the bar closes.
    fn find_focus(&self, window: &mut Window, cx: &mut Context<Self>);

    /// Draws again after the marks or the filtered rows changed. `keep` holds the selection on its
    /// records.
    fn find_redraw(&mut self, keep: bool, cx: &mut Context<Self>);
}

/// Scans the next chunk of a table: what is drawn, so a masked value is searched as its mask.
pub(crate) fn step_table(scan: &mut Scan, page: &TabularPage, masks: Option<&Masks>) {
    scan.step(page.row_count, page.columns.len(), |row, column| {
        let chunk = page.chunks.get(column)?;
        if chunk.is_null(row) {
            return None;
        }
        let value = chunk.text(row);
        let name = &page.columns.get(column)?.name;
        let masked = masks.and_then(|m| m.apply(name, &value));
        Some(masked.unwrap_or_else(|| value.into_owned()))
    });
}

/// Scans the next chunk of a key's field and value rows. The console reads a NULL as empty text,
/// the key view skips it.
pub(crate) fn step_key_value(scan: &mut Scan, page: &KeyValuePage, null_as_empty: bool) {
    scan.step(page.row_count, 2, |row, column| {
        let chunk = if column == 0 {
            &page.fields
        } else {
            &page.values
        };
        (null_as_empty || !chunk.is_null(row)).then(|| chunk.text(row).into_owned())
    });
}

pub(crate) fn reveal_cell(grid: &Entity<GridView>, row: usize, column: usize, cx: &mut gpui::App) {
    let at = Pos {
        row: row as u64,
        column,
    };
    grid.update(cx, |grid, cx| grid.show_cell(at, cx));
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
    /// The rows of a `count`-row page to draw: all of them, or what the search leaves.
    pub(crate) fn drawn(&self, count: usize) -> Vec<usize> {
        self.filtered().unwrap_or_else(|| (0..count).collect())
    }

    pub(crate) fn filtered(&self) -> Option<Vec<usize>> {
        let scan = self.scan.as_ref().filter(|_| self.filter_rows)?.borrow();
        scan.done.then(|| scan.rows.clone())
    }

    /// Whether a row holds a match, and whether it is the one the bar stands on.
    pub(crate) fn matched(&self, row: usize) -> Option<bool> {
        let held = self
            .scan
            .as_ref()?
            .borrow()
            .rows
            .binary_search(&row)
            .is_ok();
        held.then(|| self.current().is_some_and(|(at, _)| at == row))
    }

    /// Whether a cell holds a match, and whether it is the one the bar stands on.
    pub(crate) fn matched_cell(&self, row: usize, column: usize) -> Option<bool> {
        let held = self.scan.as_ref()?.borrow().has(row, column);
        held.then(|| self.current() == Some((row, column)))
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
    view.find_focus(window, cx);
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
    let loaded = view.find_rows().is_some();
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
        if view.find_rows().is_none() {
            let find = view.find_mut();
            find.task = None;
            find.scan = None;
            cx.notify();
            return;
        }
        view.find_step(&mut scan.borrow_mut());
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

/// The display position of the current match.
pub(crate) fn current_match<H: FindHost>(view: &H) -> Option<(usize, usize)> {
    let (row, column) = view.find().current()?;
    view.find_position(row, column)
}

fn go_to_match<H: FindHost>(view: &mut H, cx: &mut Context<H>) {
    if let Some((row, column)) = current_match(view) {
        view.find_reveal(row, column, cx);
    }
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
    let rows = view.find_rows().unwrap_or(0) as i64;
    match view.find().filtered() {
        Some(shown) => {
            let args = [
                ("shown", Arg::from(shown.len() as i64)),
                ("count", Arg::from(rows)),
            ];
            let key = if H::DOCUMENTS {
                studio::SEARCH_SCOPE_FILTERED_DOCUMENTS_STATUS
            } else {
                studio::SEARCH_SCOPE_FILTERED_ROWS_STATUS
            };
            say_with(key, &args, cx)
        }
        None => {
            let args = [("count", Arg::from(rows))];
            let key = if H::DOCUMENTS {
                studio::SEARCH_SCOPE_DOCUMENTS_STATUS
            } else {
                studio::SEARCH_SCOPE_ROWS_STATUS
            };
            say_with(key, &args, cx)
        }
    }
}

/// The search filters every loaded row away.
pub(crate) fn no_matches<H: FindHost>(cx: &mut Context<H>) -> AnyElement {
    let view = cx.entity().downgrade();
    let show_all_id = format!("{}show-all-rows", H::PREFIX);
    let button = action_button(show_all_id)
        .label(say(studio::SEARCH_SHOW_ALL_ROWS_LABEL, cx))
        .variant(ButtonVariant::Dialog)
        .on_press(move |_, cx| {
            view.update(cx, show_all).ok();
        });
    let panel = empty_state(say(studio::COMMON_NO_MATCHING_ROWS_EMPTY, cx))
        .icon("search")
        .fill(true)
        .child(button);
    let testid = format!("{}no-matching-rows", H::PREFIX);
    mark(testid, div().size_full().child(panel)).into_any_element()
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
            ("total", Arg::Count(total as i64)),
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
    let labels = find_labels(common::ACTION_CLOSE_LABEL, cx);
    let query = host.find().query.clone();
    let options = FindOptions {
        match_case: query.match_case,
        whole_word: query.whole_word,
        regex: query.regex,
    };
    let tooltip = say(
        if host.find().filter_rows {
            studio::SEARCH_FILTERING_ROWS_TOOLTIP
        } else {
            studio::SEARCH_FILTER_ROWS_TOOLTIP
        },
        cx,
    );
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
                option.flip(
                    &mut query.match_case,
                    &mut query.whole_word,
                    &mut query.regex,
                );
                research(view, cx);
            });
        })
        .invalid(host.find().error.is_some())
        .no_matches(held == 0)
        .on_previous(press(|view, _, cx| step_match(view, -1, cx)))
        .on_next(press(|view, _, cx| step_match(view, 1, cx)))
        .on_close(press(close))
        .child(filter_rows)
        .child(mark(
            id("scope"),
            subtle(scope_line(host, cx)).text_scale(TextSize::Sm),
        ));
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

#[cfg(test)]
mod tests {
    use kira_studio::page::{Chunk, PagePosition, RedisType, Strategy};

    use super::*;

    #[test]
    fn a_null_value_is_empty_text_or_nothing() {
        let chunk = |data: &str, end: u32, nulls: u8| {
            Chunk::new(data.into(), vec![0, end], vec![nulls], vec![], vec![])
        };
        let page = KeyValuePage {
            position: PagePosition {
                offset: Some(0),
                page_size: 1,
                has_more: false,
                next_token: None,
                prev_token: None,
                strategy: Strategy::Offset,
                truncated: false,
            },
            redis_type: RedisType::String,
            ttl_ms: None,
            memory_bytes: None,
            fields: chunk("value", 5, 0).unwrap(),
            values: chunk("", 0, 1).unwrap(),
            row_count: 1,
            byte_size: 0.0,
            fetched_at: 0.0,
        };
        let empty_cells = |null_as_empty| {
            let query = Query {
                text: "^$".to_owned(),
                regex: true,
                ..Query::default()
            };
            let mut scan = Scan::new(&query).unwrap().unwrap();
            step_key_value(&mut scan, &page, null_as_empty);
            scan.total
        };
        assert_eq!(empty_cells(true), 1);
        assert_eq!(empty_cells(false), 0);
    }
}
