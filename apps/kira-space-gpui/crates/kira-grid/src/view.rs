//! The grid view: only the rows and columns in the viewport become elements.

use kira_ui::panel::GripKey;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use unicode_width::UnicodeWidthChar as _;

use gpui::{
    AnyElement, AnyView, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, OngoingScroll, ParentElement as _, Pixels, Render, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px, relative,
};
use kira_ui::style::font_size;
use kira_ui::tokens::colours;
use kira_ui::{KiraStyle as _, TextSize, mark, text};

use crate::clipboard::columns_to_tsv;
use crate::layout::{self, ScrollTop};
use crate::selection::{Pos, Selection};
use crate::{GridEvent, RowSource, drag, scrollbar};

pub(crate) const GUTTER: f64 = 56.0;
/// Advance of one mono character per point of font size.
const ADVANCE: f64 = 0.6;
/// How much of a cell measures its column.
const MEASURE_CHARS: usize = 512;
/// Characters a cell draws: the rest is beyond any column width.
pub(crate) const DRAWN_CHARS: usize = 2000;

/// A column drag in progress.
#[derive(Clone, Copy)]
pub(crate) struct Resize {
    pub(crate) column: usize,
    pub(crate) from: Pixels,
    pub(crate) width: f64,
}

/// A header drag that may become a column move.
#[derive(Clone, Copy)]
pub(crate) struct Drag {
    pub(crate) from: usize,
    pub(crate) x: Pixels,
    pub(crate) over: Option<usize>,
    pub(crate) moved: bool,
}

/// The names a grid's rows and cells are marked with; a driver tells two grids apart by them.
#[derive(Clone, Copy)]
pub struct GridMarks {
    pub(crate) row: &'static str,
    pub(crate) cell: &'static str,
    pub(crate) header: &'static str,
    pub(crate) gutter: &'static str,
}

impl GridMarks {
    pub const DATA: Self = Self {
        row: "grid-row",
        cell: "grid-cell",
        header: "grid-header-cell",
        gutter: "grid-gutter-cell",
    };
    pub const CONSOLE_RESULT: Self = Self {
        row: "console-result-row",
        cell: "console-result-cell",
        header: "console-result-header-cell",
        gutter: "console-result-gutter-cell",
    };
}

/// The grid over one row source.
pub struct GridView {
    pub(crate) marks: GridMarks,
    /// Each cell is a closed box of a stronger line.
    pub(crate) ruled: bool,
    pub(crate) source: Rc<dyn RowSource>,
    pub(crate) widths: Vec<f64>,
    /// The font size `widths` were measured at.
    measured_at: f32,
    /// Widths the user dragged, by column key: they outlive a reload.
    dragged: HashMap<SharedString, f64>,
    pub(crate) top: ScrollTop,
    pub(crate) left: f64,
    /// The scroll gesture under way, which holds its axis.
    gesture: OngoingScroll,
    /// Of the body, as last painted.
    pub(crate) size: (f64, f64),
    /// Of the body's top left corner in the window, as last painted.
    pub(crate) origin: (f64, f64),
    pub(crate) selecting: Option<drag::Selecting>,
    /// The row last scrolled into view, until the user scrolls away.
    pub(crate) revealed: Option<u64>,
    pub(crate) selection: Selection,
    pub(crate) resize: Option<Resize>,
    /// The resize grips' focus, by column key.
    pub(crate) grips: RefCell<HashMap<SharedString, FocusHandle>>,
    /// Shared by the cells' nav buttons, which take no Tab stop.
    pub(crate) nav_focus: OnceCell<FocusHandle>,
    pub(crate) drag: Option<Drag>,
    pub(crate) thumb: Option<scrollbar::Grab>,
    /// The pointer is inside the body: the thumbs show.
    hovered: bool,
    /// The host's input, drawn over its cell.
    editor: Option<(Pos, AnyView)>,
    /// The row count [`GridEvent::NearEnd`] was last sent for.
    ended_at: Option<u64>,
    /// Whether values are tinted by their type.
    pub(crate) coloured: bool,
    pub(crate) focus: Option<FocusHandle>,
}

impl EventEmitter<GridEvent> for GridView {}

pub(crate) fn row_height() -> f64 {
    f64::from(f32::from(kira_ui::style::row_height()))
}

const CONTEXT: &str = "DataGrid";
/// What one arrow on a resize grip moves.
const GRIP_STEP: f64 = 10.0;

/// The widths a source gets before the user drags any: measured, then floored by their headers.
pub fn natural_widths(source: &dyn RowSource) -> Vec<f64> {
    let mut widths = measured(source);
    floor_headers(&mut widths, source);
    widths
}

/// The lengths a grid draws by.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub gutter: f64,
    pub row: f64,
}

pub fn metrics() -> Metrics {
    Metrics {
        gutter: GUTTER,
        row: row_height(),
    }
}

/// One drawn line: line breaks would grow the row.
pub fn drawn(value: &str) -> SharedString {
    let mut out: String = value
        .chars()
        .take(DRAWN_CHARS)
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if value.chars().nth(DRAWN_CHARS).is_some() {
        out.push('…');
    }
    out.into()
}

fn header_floor(source: &dyn RowSource, column: usize) -> f64 {
    let chars = source.columns()[column].title.chars().count();
    let info = source.header(column);
    let name = chars as f64 * ADVANCE * f64::from(f32::from(TextSize::Sm.size()));
    layout::header_floor(name, info.sortable, info.key.is_some())
}

/// Keys and sorting can arrive after a column settled, so every new source is floored again.
fn floor_headers(widths: &mut [f64], source: &dyn RowSource) {
    for (column, width) in widths.iter_mut().enumerate() {
        *width = width.max(header_floor(source, column));
    }
}

/// The advances `text` takes: CJK and emoji take two.
fn advances(text: &str) -> usize {
    text.chars()
        .take(MEASURE_CHARS)
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

fn measured(source: &dyn RowSource) -> Vec<f64> {
    let advance = ADVANCE * f64::from(f32::from(TextSize::Md.size()));
    let wide = |chars: usize| chars as f64 * advance;
    source
        .columns()
        .iter()
        .enumerate()
        .map(|(column, header)| {
            let cells = (0..source.row_count().min(layout::SAMPLE_ROWS)).map(|row| {
                let cell = source.cell(row, column);
                wide(advances(&cell.text))
            });
            layout::initial_width(wide(header.title.chars().count()), cells)
        })
        .collect()
}

impl GridView {
    pub fn new(source: Rc<dyn RowSource>) -> Self {
        let mut widths = measured(source.as_ref());
        floor_headers(&mut widths, source.as_ref());
        Self {
            marks: GridMarks::DATA,
            ruled: false,
            source,
            widths,
            measured_at: font_size(),
            dragged: HashMap::new(),
            top: ScrollTop::default(),
            left: 0.0,
            size: (0.0, 0.0),
            origin: (0.0, 0.0),
            selecting: None,
            revealed: None,
            selection: Selection::None,
            resize: None,
            grips: RefCell::default(),
            nav_focus: OnceCell::new(),
            drag: None,
            thumb: None,
            hovered: false,
            gesture: OngoingScroll::default(),
            editor: None,
            ended_at: None,
            coloured: true,
            focus: None,
        }
    }

    /// Rules that read apart, as the proof window's tables draw them.
    #[must_use]
    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }

    #[must_use]
    pub fn with_marks(mut self, marks: GridMarks) -> Self {
        self.marks = marks;
        self
    }

    /// The widths the user set, by column key.
    pub fn widths_set(&self) -> &HashMap<SharedString, f64> {
        &self.dragged
    }

    pub fn set_coloured(&mut self, coloured: bool, cx: &mut Context<Self>) {
        if self.coloured != coloured {
            self.coloured = coloured;
            cx.notify();
        }
    }

    /// Restores widths saved from an earlier run; they apply from the next source.
    pub fn restore_widths(&mut self, widths: HashMap<SharedString, f64>) {
        self.dragged = widths;
    }

    pub fn source(&self) -> &Rc<dyn RowSource> {
        &self.source
    }

    /// Shows another page from its top; the horizontal position and dragged widths stay.
    pub fn set_source(&mut self, source: Rc<dyn RowSource>, cx: &mut Context<Self>) {
        self.widths = self.widths_for(source.as_ref());
        floor_headers(&mut self.widths, source.as_ref());
        self.source = source;
        self.top = ScrollTop::default();
        self.revealed = None;
        self.selection = Selection::None;
        self.ended_at = None;
        cx.notify();
    }

    /// Redraws the same rows from a new source, keeping scroll and selection: staged edits,
    /// search marks and sort arrows.
    pub fn replace_source(&mut self, source: Rc<dyn RowSource>, cx: &mut Context<Self>) {
        if source.columns() != self.source.columns() {
            self.widths = self.widths_for(source.as_ref());
        }
        floor_headers(&mut self.widths, source.as_ref());
        self.source = source;
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        if self.selection.rows(rows).last().is_some_and(|&r| r >= rows)
            || self
                .selection
                .columns(columns)
                .last()
                .is_some_and(|&c| c >= columns)
        {
            self.selection = Selection::None;
        }
        cx.notify();
    }

    /// Keeps the scroll position a row and part of one after the row density changed.
    fn follow_density(&mut self) {
        let rows = self.source.row_count();
        self.top = self.top.scrolled(0.0, rows, row_height(), self.size.1);
    }

    /// Measures again after the Appearance font size changed; dragged widths stay.
    fn follow_font_size(&mut self) {
        if self.measured_at.to_bits() == font_size().to_bits() {
            return;
        }
        self.measured_at = font_size();
        let mut widths = measured(self.source.as_ref());
        for (width, column) in widths.iter_mut().zip(self.source.columns()) {
            if let Some(dragged) = self.dragged.get(&column.key) {
                *width = *dragged;
            }
        }
        floor_headers(&mut widths, self.source.as_ref());
        self.widths = widths;
    }

    /// Dragged widths win, then the width a column already settled at, so a reload does not
    /// move columns; a new column is measured.
    fn widths_for(&self, source: &dyn RowSource) -> Vec<f64> {
        let settled: HashMap<&SharedString, f64> = self
            .source
            .columns()
            .iter()
            .map(|column| &column.key)
            .zip(self.widths.iter().copied())
            .collect();
        let columns = source.columns();
        let fresh = columns.iter().any(|c| !settled.contains_key(&c.key));
        let measured = if fresh { measured(source) } else { Vec::new() };
        columns
            .iter()
            .enumerate()
            .map(|(at, column)| {
                let kept = self.dragged.get(&column.key).or(settled.get(&column.key));
                kept.copied().unwrap_or_else(|| measured[at])
            })
            .collect()
    }

    /// Draws `editor` over `at` until the next call. The host owns the input and its keys.
    pub fn set_editor(&mut self, editor: Option<(Pos, AnyView)>, cx: &mut Context<Self>) {
        self.editor = editor;
        if let Some((at, _)) = &self.editor {
            let at = *at;
            self.reveal(at, cx);
        }
        cx.notify();
    }

    pub(crate) fn editor_at(&self, at: Pos) -> Option<AnyView> {
        self.editor
            .as_ref()
            .filter(|(pos, _)| *pos == at)
            .map(|(_, view)| view.clone())
    }

    /// Scrolls `at` into view.
    pub fn show_cell(&mut self, at: Pos, cx: &mut Context<Self>) {
        self.reveal(at, cx);
    }

    /// Pixels scrolled down from the first row, and right from the first column.
    pub fn scroll_offset(&self) -> (f64, f64) {
        (
            self.top.row as f64 * row_height() + self.top.offset,
            self.left,
        )
    }

    /// Returns to a saved [`GridView::scroll_offset`]; the next draw clamps it to the content.
    pub fn restore_scroll(&mut self, top: f64, left: f64, cx: &mut Context<Self>) {
        let row = (top.max(0.0) / row_height()).floor();
        self.top = ScrollTop {
            row: row as u64,
            offset: top.max(0.0) - row * row_height(),
        };
        self.left = left.max(0.0);
        cx.notify();
    }

    /// Takes the keys back, after an editor closes.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.focus {
            focus.focus(window, cx);
        }
    }

    /// The first page row in view.
    pub fn first_visible(&self) -> u64 {
        self.top.row
    }

    pub fn all_selected(&self) -> bool {
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        rows > 0
            && columns > 0
            && self.selection
                == Selection::Cells {
                    anchor: Pos::default(),
                    head: Pos {
                        row: rows - 1,
                        column: columns - 1,
                    },
                }
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        if rows == 0 || columns == 0 {
            return;
        }
        let all = Selection::Cells {
            anchor: Pos::default(),
            head: Pos {
                row: rows - 1,
                column: columns - 1,
            },
        };
        self.select(all, cx);
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if selection == self.selection {
            return;
        }
        self.selection = selection;
        let columns = self.source.columns().len();
        let rows = self.selection.rows(self.source.row_count());
        let spanned = self.selection.columns(columns);
        if let (Some(&first), Some(&last), Some(&left), Some(&right)) =
            (rows.first(), rows.last(), spanned.first(), spanned.last())
        {
            let (anchor, head) = match self.selection {
                Selection::Cells { anchor, head } => {
                    ((anchor.row, anchor.column), (head.row, head.column))
                }
                _ => ((first, left), (last, right)),
            };
            cx.emit(GridEvent::Selection { anchor, head });
        }
        cx.notify();
    }

    pub(crate) fn total_width(&self) -> f64 {
        self.widths.iter().sum()
    }

    /// The width cells have beside the gutter.
    pub(crate) fn body_width(&self) -> f64 {
        (self.size.0 - GUTTER).max(0.0)
    }

    fn scroll_by(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let rows = self.source.row_count();
        if dy != 0.0 {
            self.revealed = None;
        }
        self.top = self.top.scrolled(dy, rows, row_height(), self.size.1);
        let end = (self.total_width() - self.body_width()).max(0.0);
        self.left = (self.left + dx).clamp(0.0, end);
        cx.notify();
    }

    pub(crate) fn reveal(&mut self, at: Pos, cx: &mut Context<Self>) {
        self.reveal_row(at.row, cx);
        self.left = layout::reveal_column(&self.widths, at.column, self.left, self.body_width());
    }

    /// Scrolls up or down to a row, leaving the columns where they are.
    pub(crate) fn reveal_row(&mut self, row: u64, cx: &mut Context<Self>) {
        self.revealed = Some(row);
        let rows = self.source.row_count();
        self.top = self.top.revealing(row, rows, row_height(), self.size.1);
        cx.notify();
    }

    /// The selection as tab-separated text of what the grid shows.
    pub fn selection_tsv(&self) -> Option<String> {
        if self.selection.is_empty() {
            return None;
        }
        let rows = self.selection.rows(self.source.row_count());
        let columns = self.selection.columns(self.source.columns().len());
        Some(columns_to_tsv(rows, &columns, |row, column| {
            self.source.copy_text(row, column)
        }))
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(tsv) = self.selection_tsv() {
            cx.write_to_clipboard(ClipboardItem::new_string(tsv));
            cx.emit(GridEvent::Copied);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Modifiers {
            shift,
            platform,
            control,
            ..
        } = event.keystroke.modifiers;
        let command = platform || control;
        // The editor's input has the keys.
        if self.editor.is_some() {
            return false;
        }
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        let key = event.keystroke.key.as_str();
        // Pasting into an empty result adds rows.
        if key == "v" && command && columns > 0 {
            cx.emit(GridEvent::Paste);
            return true;
        }
        if rows == 0 || columns == 0 {
            return false;
        }
        match key {
            "c" if command => {
                self.copy(cx);
                return true;
            }
            "a" if command => {
                self.select_all(cx);
                return true;
            }
            "delete" | "backspace" if !self.selection.is_empty() => {
                cx.emit(if command {
                    GridEvent::DeleteRows
                } else {
                    GridEvent::Clear
                });
                return true;
            }
            // Row selection only: it names unambiguous rows.
            "d" if command && matches!(self.selection, Selection::Rows { .. }) => {
                cx.emit(GridEvent::DuplicateRows);
                return true;
            }
            "escape" => {
                self.select(Selection::None, cx);
                return true;
            }
            "enter" | "f2" => {
                if let Some(at) = self.selection.head() {
                    cx.emit(GridEvent::Activate {
                        row: at.row,
                        column: at.column,
                    });
                }
                return true;
            }
            _ => {}
        }
        if key == "tab" && !command {
            return self.step_cell(shift, cx);
        }
        let page = ((self.size.1 / row_height()).floor() as u64).max(1);
        let Some(from) = self.selection.head() else {
            if matches!(key, "up" | "down" | "left" | "right") {
                self.select(Selection::cell(Pos::default()), cx);
                return true;
            }
            return false;
        };
        let mut to = from;
        match key {
            "up" if command => to.row = 0,
            "down" if command => to.row = rows - 1,
            "up" => to.row = from.row.saturating_sub(1),
            "down" => to.row = (from.row + 1).min(rows - 1),
            "left" if command => to.column = 0,
            "right" if command => to.column = columns - 1,
            "left" => to.column = from.column.saturating_sub(1),
            "right" => to.column = (from.column + 1).min(columns - 1),
            "pageup" => to.row = from.row.saturating_sub(page),
            "pagedown" => to.row = (from.row + page).min(rows - 1),
            "home" => {
                to.column = 0;
                if command {
                    to.row = 0;
                }
            }
            "end" => {
                to.column = columns - 1;
                if command {
                    to.row = rows - 1;
                }
            }
            _ => return false,
        }
        let next = self.selection.move_to(to, shift);
        self.select(next, cx);
        self.reveal(to, cx);
        true
    }

    /// Tab's step, Shift+Tab's when `back`: along the row, then through the next gutter, which
    /// selects that row. False at either end of the grid.
    pub fn step_cell(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let rows = self.source.row_count();
        let columns = self.source.columns().len();
        let Some(head) = self.selection.head().filter(|_| columns > 0) else {
            return false;
        };
        // `None` is the row's gutter.
        let column = match self.selection {
            Selection::Rows { .. } => None,
            _ => Some(head.column),
        };
        let to = match (column, back) {
            (None, false) => (head.row, Some(0)),
            (Some(c), false) if c + 1 < columns => (head.row, Some(c + 1)),
            (Some(_), false) if head.row + 1 < rows => (head.row + 1, None),
            (Some(0), true) => (head.row, None),
            (Some(c), true) => (head.row, Some(c - 1)),
            (None, true) if head.row > 0 => (head.row - 1, Some(columns - 1)),
            _ => return false,
        };
        let (row, column) = to;
        let next = match column {
            Some(column) => Selection::cell(Pos { row, column }),
            None => Selection::None.click_row(row, false, false),
        };
        self.select(next, cx);
        let column = column.unwrap_or(0);
        self.reveal(Pos { row, column }, cx);
        true
    }

    pub(crate) fn press_cell(&mut self, at: Pos, event: &MouseDownEvent, cx: &mut Context<Self>) {
        match event.button {
            MouseButton::Right => {
                if !self.selection.contains(at) {
                    self.select(Selection::cell(at), cx);
                }
                cx.emit(GridEvent::Menu {
                    row: at.row,
                    column: at.column,
                    at: event.position,
                });
            }
            _ => {
                let next = self.selection.move_to(at, event.modifiers.shift);
                self.select(next, cx);
                self.start_selecting(event.position, cx);
                if event.click_count == 2 {
                    cx.emit(GridEvent::Activate {
                        row: at.row,
                        column: at.column,
                    });
                }
            }
        }
    }

    pub(crate) fn released(&mut self, cx: &mut Context<Self>) {
        if self.resize.take().is_some() {
            cx.emit(GridEvent::Resized);
        }
        self.selecting = None;
        self.thumb = None;
        if let Some(drag) = self.drag.take()
            && drag.moved
            && let Some(to) = drag.over
            && to != drag.from
        {
            cx.emit(GridEvent::Reorder {
                from: drag.from,
                to,
            });
        }
        cx.notify();
    }

    pub(crate) fn moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // The release was missed: the width on screen is still the one to keep.
            if self.resize.take().is_some() {
                cx.emit(GridEvent::Resized);
            }
            self.selecting = None;
            self.drag = None;
            self.thumb = None;
            return;
        }
        if let Some(drag) = &mut self.drag
            && f32::from(event.position.x - drag.x).abs() > 4.0
        {
            drag.moved = true;
        }
        if self.thumb.is_some() {
            self.drag_thumb(event.position, cx);
            return;
        }
        self.drag_selection(event.position, cx);
        let Some(resize) = self.resize else {
            return;
        };
        let delta = f64::from(f32::from(event.position.x - resize.from));
        let floor = header_floor(self.source.as_ref(), resize.column);
        let width = (resize.width + delta).max(floor);
        if let (Some(slot), Some(column)) = (
            self.widths.get_mut(resize.column),
            self.source.columns().get(resize.column),
        ) {
            *slot = width;
            self.dragged.insert(column.key.clone(), width);
            cx.notify();
        }
    }

    /// A grip's keys step a column as a drag does: Home takes the floor, End has no bound.
    pub(crate) fn step_width(&mut self, column: usize, key: GripKey, cx: &mut Context<Self>) {
        let (Some(&width), Some(meta)) =
            (self.widths.get(column), self.source.columns().get(column))
        else {
            return;
        };
        let floor = header_floor(self.source.as_ref(), column);
        let next = match key {
            GripKey::Back => (width - GRIP_STEP).max(floor),
            GripKey::On => width + GRIP_STEP,
            GripKey::Home => floor,
            GripKey::End => return,
        };
        self.dragged.insert(meta.key.clone(), next);
        self.widths[column] = next;
        cx.emit(GridEvent::Resized);
        cx.notify();
    }

    pub(crate) fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle(cx), cx);
    }

    fn focus_handle(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.focus.get_or_insert_with(|| cx.focus_handle()).clone()
    }
}

impl Focusable for GridView {
    /// The handle exists from the first draw or the first call of [`GridView::focus`].
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.focus.clone().unwrap_or_else(|| cx.focus_handle())
    }
}

impl Render for GridView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_font_size();
        self.follow_density();
        // The grid steps cells with Tab.
        kira_core::shortcuts::claim_tab(cx, CONTEXT);
        let focus = self.focus_handle(cx);
        let rows = self.source.row_count();
        let height = row_height();
        self.top = self.top.clamped(rows, height, self.size.1);
        // A restored offset may pass the end; the width is unknown before the first layout.
        if self.size.0 > 0.0 {
            let end = (self.total_width() - self.body_width()).max(0.0);
            self.left = self.left.min(end);
        }
        let (shown, start) = layout::visible_columns(&self.widths, self.left, self.body_width());
        let visible = self.top.visible(rows, height, self.size.1);
        if visible.end == rows && rows > 0 && self.ended_at != Some(rows) {
            self.ended_at = Some(rows);
            cx.emit(GridEvent::NearEnd);
        }
        let lines: Vec<_> = visible
            .map(|row| {
                let y = (row - self.top.row) as f64 * height - self.top.offset;
                self.row(row, y, &shown, start, cx)
            })
            .collect();
        let grid = cx.entity();
        // The body's size is known only once painted.
        let measure = canvas(
            move |bounds, _, cx| {
                let size = (
                    f64::from(f32::from(bounds.size.width)),
                    f64::from(f32::from(bounds.size.height)),
                );
                let origin = (
                    f64::from(f32::from(bounds.origin.x)),
                    f64::from(f32::from(bounds.origin.y)),
                );
                let grid = grid.clone();
                // gpui drops a notify while a frame is drawn.
                cx.defer(move |cx| {
                    grid.update(cx, |grid, cx| {
                        grid.origin = origin;
                        if grid.size != size {
                            let shorter = size.1 < grid.size.1;
                            grid.size = size;
                            // A panel opening below takes height from a row just revealed.
                            if let Some(row) = grid.revealed.filter(|_| shorter) {
                                let rows = grid.source.row_count();
                                grid.top = grid.top.revealing(row, rows, row_height(), size.1);
                            }
                            cx.notify();
                        }
                    });
                });
            },
            {
                let grid = cx.entity().downgrade();
                // A drag keeps its pointer and release outside the grid.
                let held =
                    self.thumb.is_some() || self.resize.is_some() || self.selecting.is_some();
                move |_, (), window, _| {
                    if held {
                        scrollbar::follow(grid, window);
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let body = div()
            .id("body")
            .on_hover(cx.listener(|grid, over: &bool, _, cx| {
                grid.hovered = *over;
                cx.notify();
            }))
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&focus)
            .key_context(CONTEXT)
            .on_key_down(cx.listener(|grid, event: &KeyDownEvent, window, cx| {
                let tab = event.keystroke.key == "tab" && grid.editor.is_none();
                if grid.key(event, cx) {
                    cx.stop_propagation();
                } else if tab {
                    // Past either end, Tab leaves the grid.
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                }
            }))
            .on_scroll(cx.listener(move |grid, event: &ScrollEvent, _, cx| {
                let mut delta = event.delta.pixel_delta(px(height as f32));
                // A trackpad gesture is held to its dominant axis, until a clear move across it or
                // a pause lets it pick again. A wheel is not filtered.
                if event.delta.precise() {
                    grid.gesture.filter(&mut delta, event.touch_phase);
                }
                grid.scroll_by(
                    -f64::from(f32::from(delta.x)),
                    -f64::from(f32::from(delta.y)),
                    cx,
                );
                cx.stop_propagation();
            }))
            .child(measure)
            .child(mark(
                "grid-canvas",
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px((GUTTER + self.total_width() - self.left) as f32))
                    .children(lines),
            ))
            .children((rows == 0).then(|| self.empty_state()).flatten())
            .children(
                (self.hovered || self.thumb.is_some())
                    .then(|| self.scrollbars(cx))
                    .into_iter()
                    .flatten(),
            );
        let host = div()
            .id("grid-host")
            .size_full()
            .flex()
            .flex_col()
            .text_scale(TextSize::Md)
            // The data font's own line, as the web's `normal`.
            .line_height(relative(kira_ui::scale::GRID_LINE))
            .text_color(colours::FG)
            .bg(colours::BG.hsla())
            .on_mouse_move(cx.listener(|grid, event: &MouseMoveEvent, _, cx| grid.moved(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|grid, _, _, cx| grid.released(cx)),
            )
            .child(self.header(&shown, start, cx))
            .child(mark("grid-viewport", body).focus(&focus).scroll_at(
                self.left,
                self.top.row as f64 * height + self.top.offset,
                GUTTER + self.total_width(),
                rows as f64 * height,
            ));
        mark("grid-host", host).flag("select-all", self.all_selected())
    }
}

impl GridView {
    fn empty_state(&self) -> Option<AnyElement> {
        let message = self.source.empty()?;
        let note = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(colours::FG_SUBTLE)
            .child(text(message));
        Some(mark("grid-no-rows", note).into_any_element())
    }
}

#[cfg(test)]
pub(crate) fn test_columns(names: [&str; 2]) -> Vec<crate::GridColumn> {
    names
        .map(|name| crate::GridColumn {
            key: name.to_owned().into(),
            title: name.to_owned().into(),
            type_name: "int4".into(),
            tip: Default::default(),
        })
        .to_vec()
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use kira_core::clock::Clock;

    use super::*;
    use crate::{Cell, GridColumn};

    struct Million(Vec<GridColumn>);

    impl RowSource for Million {
        fn columns(&self) -> &[GridColumn] {
            &self.0
        }

        fn row_count(&self) -> u64 {
            1_000_000
        }

        fn cell(&self, row: u64, column: usize) -> Cell {
            Cell {
                text: format!("{row}:{column}").into(),
                null: column == 1,
                ..Cell::default()
            }
        }
    }

    /// A larger Appearance font widens measured columns and keeps the dragged one.
    #[gpui::test]
    fn a_font_change_measures_again(cx: &mut TestAppContext) {
        let columns = test_columns(["a_long_column_name", "another_long_column"]);
        let mut grid = GridView::new(Rc::new(Million(columns.clone())));
        grid.restore_widths([(columns[1].key.clone(), 500.0)].into());
        grid.follow_font_size();
        let before = grid.widths.clone();

        cx.update(|cx| kira_ui::theme::set_font_size(20.0, cx));
        grid.follow_font_size();
        assert!(grid.widths[0] > before[0]);
        assert_eq!(grid.widths[1], 500.0);
    }

    /// Keys reach the far end of a large source, and the view follows the cursor there.
    #[gpui::test]
    fn keys_move_the_selection_and_the_view(cx: &mut TestAppContext) {
        cx.update(Clock::install_system);
        let columns = test_columns(["a", "b"]);
        let (grid, cx) = cx.add_window_view(|window, cx| {
            let mut grid = GridView::new(Rc::new(Million(columns.clone())));
            grid.take_focus(window, cx);
            grid
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down cmd-down shift-up shift-right");
        grid.read_with(cx, |grid, _| {
            assert_eq!(
                grid.selection_tsv().as_deref(),
                Some("999998:0\t\n999999:0\t")
            );
            assert!(grid.top.row > 999_000);
        });
    }
}
