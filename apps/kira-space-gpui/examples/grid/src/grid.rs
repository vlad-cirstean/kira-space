use std::collections::{HashMap, HashSet};
use std::ops::Range;

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Div, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, Render, ScrollStrategy, SharedString, Styled, Subscription, Window,
    actions, div, prelude::FluentBuilder, px, relative,
};
use gpui_component::{
    ActiveTheme, Sizable, Size,
    input::{InputEvent, Textarea, TextareaState},
    table::{Column, DataTable, TableDelegate, TableState},
};
use harness::{
    Tokens,
    hook::{self, Node},
};

use crate::clipboard::{parse_delimited, to_tsv};
use crate::source::{Cell, Source, TypeClass};

pub(crate) type Table = TableState<GridDelegate>;

actions!(
    kira_grid,
    [
        MoveUp,
        MoveDown,
        MoveLeft,
        MoveRight,
        ExtendUp,
        ExtendDown,
        ExtendLeft,
        ExtendRight,
        FirstCol,
        LastCol,
        PageUp,
        PageDown,
        SelectAll,
        EscapeKey,
        TabKey,
        EnterKey,
        StartEdit,
        ClearCells,
        Copy,
        Paste
    ]
);

const NOT_EDITING: &str = "KiraGrid && !Input";
/// `DataTable` binds the navigation keys in its own, deeper context; these have to match there too.
const IN_TABLE: &str = "KiraGrid > DataTable";
const EDITING: &str = "KiraGrid > Input";

pub(crate) fn bind_keys(cx: &mut App) {
    let mac = cx.platform_info().is_mac();
    let (select_all, copy, paste) = if mac {
        ("cmd-a", "cmd-c", "cmd-v")
    } else {
        ("ctrl-a", "ctrl-c", "ctrl-v")
    };
    let ctx = Some(NOT_EDITING);
    let table = Some(IN_TABLE);
    cx.bind_keys([
        KeyBinding::new("up", MoveUp, table),
        KeyBinding::new("down", MoveDown, table),
        KeyBinding::new("left", MoveLeft, table),
        KeyBinding::new("right", MoveRight, table),
        KeyBinding::new("shift-up", ExtendUp, table),
        KeyBinding::new("shift-down", ExtendDown, table),
        KeyBinding::new("home", FirstCol, table),
        KeyBinding::new("end", LastCol, table),
        KeyBinding::new("pageup", PageUp, table),
        KeyBinding::new("pagedown", PageDown, table),
        KeyBinding::new("escape", EscapeKey, table),
        KeyBinding::new("up", MoveUp, ctx),
        KeyBinding::new("down", MoveDown, ctx),
        KeyBinding::new("left", MoveLeft, ctx),
        KeyBinding::new("right", MoveRight, ctx),
        KeyBinding::new("shift-up", ExtendUp, ctx),
        KeyBinding::new("shift-down", ExtendDown, ctx),
        KeyBinding::new("shift-left", ExtendLeft, ctx),
        KeyBinding::new("shift-right", ExtendRight, ctx),
        KeyBinding::new("home", FirstCol, ctx),
        KeyBinding::new("end", LastCol, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("enter", EnterKey, ctx),
        KeyBinding::new("f2", StartEdit, ctx),
        KeyBinding::new("delete", ClearCells, ctx),
        KeyBinding::new("backspace", ClearCells, ctx),
        KeyBinding::new(select_all, SelectAll, ctx),
        KeyBinding::new(copy, Copy, ctx),
        KeyBinding::new(paste, Paste, ctx),
        KeyBinding::new("escape", EscapeKey, Some("KiraGrid")),
        KeyBinding::new("escape", EscapeKey, Some(EDITING)),
        KeyBinding::new("tab", TabKey, Some("KiraGrid")),
        KeyBinding::new("tab", TabKey, Some(EDITING)),
    ]);
}

const COPY_LIMIT: usize = 100_000;

/// Inclusive rectangle in data-column coordinates (the gutter is not a data column).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Selection {
    pub anchor: (usize, usize),
    pub lead: (usize, usize),
}

impl Selection {
    fn rows(&self) -> Range<usize> {
        self.anchor.0.min(self.lead.0)..self.anchor.0.max(self.lead.0) + 1
    }

    fn cols(&self) -> Range<usize> {
        self.anchor.1.min(self.lead.1)..self.anchor.1.max(self.lead.1) + 1
    }

    fn contains(&self, row: usize, col: usize) -> bool {
        self.rows().contains(&row) && self.cols().contains(&col)
    }
}

struct Editor {
    row: usize,
    col: usize,
    state: Entity<TextareaState>,
    _sub: Subscription,
}

const GUTTER_W: f32 = 56.0;
/// Right space `DataTable` keeps in a header cell for a sort icon (`table_cell_padding().right`).
const SORT_ICON_SPACE: Pixels = px(8.);
const MIN_COL_W: f32 = 64.0;
const FIRST_COL_W: f32 = 96.0;
const MAX_COL_W: f32 = 480.0;
const SAMPLE_ROWS: usize = 50;
const MAX_TEXT_CHARS: usize = 2_000;
/// Advance of the data font in em; the width estimate for autofit.
const MONO_ADVANCE: f32 = 0.6;
/// Both cell paddings plus breathing room (`CELL_PADDING` in `page/columns.ts`).
const CELL_PADDING: f32 = 20.0;
/// Cell text line box in em (`.slick-cell` line height 18 px at 12 px).
const LINE_HEIGHT: f32 = 1.5;
/// Cell editor box height (the web input is 18 px, centred in the row).
const EDITOR_H: f32 = 18.0;
/// Inner left padding `Size::XSmall` gives a `Textarea`, cancelled so the text sits at the cell
/// edge.
const EDITOR_INSET: f32 = 4.0;

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub fg: gpui::Rgba,
    pub subtle: gpui::Rgba,
    pub border: gpui::Rgba,
    pub select: gpui::Rgba,
    pub focus: gpui::Rgba,
    pub dirty: gpui::Rgba,
    pub chrome: gpui::Rgba,
    pub head: gpui::Rgba,
    pub number: gpui::Rgba,
    pub boolean: gpui::Rgba,
    pub temporal: gpui::Rgba,
}

impl Palette {
    pub(crate) fn load(tokens: &Tokens) -> Self {
        Self {
            fg: tokens.color("fg"),
            subtle: tokens.color("fg-subtle"),
            border: tokens.color("border"),
            select: tokens.color("select"),
            focus: tokens.color("focus"),
            dirty: tokens.color("warn"),
            chrome: tokens.color("bg-chrome"),
            head: tokens.color("bg-elevated"),
            number: tokens.color("syntax-number"),
            boolean: tokens.color("syntax-keyword"),
            temporal: tokens.color("syntax-control"),
        }
    }

    fn type_color(&self, class: TypeClass) -> gpui::Rgba {
        match class {
            TypeClass::Number => self.number,
            TypeClass::Boolean => self.boolean,
            TypeClass::Temporal => self.temporal,
            TypeClass::Text => self.fg,
        }
    }
}

/// Text a cell paints: line breaks as one space, cut at 2,000 characters.
pub(crate) fn display_text(text: &str) -> SharedString {
    let mut out = String::with_capacity(text.len().min(MAX_TEXT_CHARS + 4));
    for (n, ch) in text.chars().enumerate() {
        if n == MAX_TEXT_CHARS {
            out.push('…');
            break;
        }
        out.push(if matches!(ch, '\n' | '\r') { ' ' } else { ch });
    }
    out.into()
}

pub struct GridDelegate {
    pub source: Source,
    columns: Vec<Column>,
    palette: Palette,
    data_font: SharedString,
    font_size: Pixels,
    head_size: Pixels,
    small_size: Pixels,
    #[cfg(feature = "bench")]
    row_height: Pixels,
    pad: Pixels,
    visible: Range<usize>,
    pub focus: FocusHandle,
    selection: Option<Selection>,
    dragging: bool,
    edits: HashMap<(usize, usize), Option<String>>,
    dirty_rows: HashSet<usize>,
    editor: Option<Editor>,
    painted: u64,
    pub status: SharedString,
}

impl GridDelegate {
    pub fn new(
        source: Source,
        tokens: &Tokens,
        data_font: SharedString,
        focus: FocusHandle,
    ) -> Self {
        let font_size = px(tokens.px("t-md"));
        let mut this = Self {
            source,
            columns: Vec::new(),
            palette: Palette::load(tokens),
            data_font,
            font_size,
            head_size: px(tokens.px("t-sm")),
            small_size: px(tokens.px("t-xs")),
            #[cfg(feature = "bench")]
            row_height: px(tokens.px("row-height")),
            pad: px(tokens.px("s-4")),
            visible: 0..0,
            focus,
            selection: None,
            dragging: false,
            edits: HashMap::new(),
            dirty_rows: HashSet::new(),
            editor: None,
            painted: 0,
            status: SharedString::default(),
        };
        this.columns = this.build_columns();
        this
    }

    /// Cells built so far, for the bench's per-frame count.
    #[cfg(feature = "bench")]
    pub fn painted(&self) -> u64 {
        self.painted
    }

    #[cfg(feature = "bench")]
    pub fn row_height(&self) -> Pixels {
        self.row_height
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    fn data_cols(&self) -> usize {
        self.source.columns().len()
    }

    fn text_width(&self, chars: usize) -> f32 {
        (chars as f32 * f32::from(self.font_size) * MONO_ADVANCE + CELL_PADDING).round()
    }

    fn build_columns(&self) -> Vec<Column> {
        let gutter = Column::new("gutter", "")
            .width(px(GUTTER_W))
            .fixed_left()
            .resizable(false)
            .movable(false)
            .p_0();
        let rows = self.source.row_count().min(SAMPLE_ROWS);
        let data = self.source.columns().iter().enumerate().map(|(col, info)| {
            let longest = (0..rows)
                .map(|row| match self.source.cell(row, col) {
                    Cell::Text(t) => t.chars().count().min(MAX_TEXT_CHARS),
                    _ => 4,
                })
                .chain([info.name.chars().count()])
                .max()
                .unwrap_or(0);
            let width = self.text_width(longest).clamp(FIRST_COL_W, MAX_COL_W);
            let column = Column::new(info.name.clone(), info.name.clone())
                .width(px(width))
                .min_width(px(MIN_COL_W))
                .max_width(px(MAX_COL_W))
                .movable(false)
                .p_0();
            if info.class == TypeClass::Number {
                column.text_right()
            } else {
                column
            }
        });
        std::iter::once(gutter).chain(data).collect()
    }

    /// Source value with staged edits on top.
    pub fn value(&self, row: usize, col: usize) -> Cell {
        match self.edits.get(&(row, col)) {
            Some(Some(text)) => Cell::Text(text.clone().into()),
            Some(None) => Cell::Null,
            None => self.source.cell(row, col),
        }
    }

    fn stage(&mut self, row: usize, col: usize, value: Option<String>) {
        self.edits.insert((row, col), value);
        self.dirty_rows.insert(row);
    }

    /// Left padding clears the 1 px border the web cell has on its left.
    fn cell_div(&self, class: TypeClass) -> Div {
        div()
            .size_full()
            .flex()
            .items_center()
            .pl(self.pad + px(1.))
            .pr(self.pad)
            .border_r_1()
            .border_color(self.palette.border)
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(self.data_font.clone())
            .text_size(self.font_size)
            .line_height(relative(LINE_HEIGHT))
            .text_color(self.palette.type_color(class))
            .when(class == TypeClass::Number, |this| this.justify_end())
    }

    fn data_cell(&self, row: usize, col: usize, cx: &mut Context<Table>) -> AnyElement {
        let class = self.source.columns()[col].class;
        if let Some(editor) = self
            .editor
            .as_ref()
            .filter(|e| e.row == row && e.col == col)
        {
            return div()
                .size_full()
                .flex()
                .items_center()
                .font_family(self.data_font.clone())
                .text_size(self.font_size)
                .child(
                    hook::mark(
                        div().relative().w_full().h(px(EDITOR_H)).overflow_hidden(),
                        "cell-editor",
                        Node {
                            text: editor.state.read(cx).value(),
                            color: self.palette.fg,
                            background: None,
                            font_size: self.font_size,
                            selected: false,
                            ..Default::default()
                        },
                    )
                    .child(
                        Textarea::new(&editor.state)
                            .with_size(Size::XSmall)
                            .appearance(false)
                            .bordered(false)
                            .p_0()
                            .ml(px(-EDITOR_INSET))
                            .text_size(self.font_size)
                            .line_height(px(EDITOR_H))
                            .h(px(EDITOR_H)),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .border_1()
                            .border_color(self.palette.focus),
                    ),
                )
                .into_any_element();
        }
        let selected = self.selection.is_some_and(|s| s.contains(row, col));
        let edited = self.edits.contains_key(&(row, col));
        let base = self
            .cell_div(class)
            .relative()
            .when(selected, |this| this.bg(self.palette.select))
            .when(edited, |this| this.text_color(self.palette.dirty))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, ev: &MouseDownEvent, window, cx| {
                    cell_down(t, row, col, ev, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(move |t, ev: &MouseMoveEvent, _, cx| {
                if t.delegate().dragging && ev.pressed_button == Some(MouseButton::Left) {
                    select(t, None, (row, col), cx);
                }
            }));
        let (text, color) = match self.value(row, col) {
            Cell::Loading => ("…".into(), self.palette.subtle),
            Cell::Null => ("NULL".into(), self.palette.subtle),
            Cell::Text(text) => (
                display_text(&text),
                if edited {
                    self.palette.dirty
                } else {
                    self.palette.type_color(class)
                },
            ),
        };
        let id = format!("grid-cell:{row}:{}", self.source.columns()[col].name);
        let node = |text: SharedString, background| Node {
            text,
            color,
            background,
            font_size: self.font_size,
            selected,
            ..Default::default()
        };
        let cell = base
            .text_color(color)
            .when(matches!(self.value(row, col), Cell::Null), |this| {
                this.italic()
            })
            .child(hook::text_child(
                text.clone(),
                format!("{id}/text"),
                node(text.clone(), None),
            ));
        let background = selected.then_some(self.palette.select);
        let mut marked = node(text, background);
        if self.selection.is_some_and(|s| s.lead == (row, col)) {
            marked.attrs.push(("active".into(), "true".into()));
        }
        hook::mark(cell, id, marked).into_any_element()
    }

    fn gutter_cell(&self, row: usize, cx: &mut Context<Table>) -> AnyElement {
        let last = self.data_cols() - 1;
        let id = format!("grid-gutter:{row}");
        let number: SharedString = (row + 1).to_string().into();
        let node = |text| Node {
            text,
            color: self.palette.subtle,
            background: Some(self.palette.head),
            font_size: self.small_size,
            selected: false,
            ..Default::default()
        };
        let cell = self
            .cell_div(TypeClass::Number)
            .relative()
            .pl_0()
            .bg(self.palette.head)
            .text_size(self.small_size)
            .text_color(self.palette.subtle)
            .when(self.dirty_rows.contains(&row), |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(self.palette.dirty),
                )
            })
            .child(hook::text_child(
                number.clone(),
                format!("{id}/text"),
                node(number.clone()),
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, ev: &MouseDownEvent, window, cx| {
                    commit_edit(t, window, cx);
                    t.delegate().focus.clone().focus(window, cx);
                    let anchor = if ev.modifiers.shift {
                        None
                    } else {
                        Some((row, 0))
                    };
                    select(t, anchor, (row, last), cx);
                }),
            );
        hook::mark(cell, id, node(number)).into_any_element()
    }
}

fn cell_down(
    t: &mut Table,
    row: usize,
    col: usize,
    ev: &MouseDownEvent,
    window: &mut Window,
    cx: &mut Context<Table>,
) {
    commit_edit(t, window, cx);
    t.delegate().focus.clone().focus(window, cx);
    if ev.click_count >= 2 {
        select(t, Some((row, col)), (row, col), cx);
        start_edit(t, row, col, window, cx);
        return;
    }
    let anchor = if ev.modifiers.shift {
        None
    } else {
        Some((row, col))
    };
    select(t, anchor, (row, col), cx);
    t.delegate_mut().dragging = true;
}

/// Moves the lead to `lead`. `anchor` of `None` keeps the current anchor (extend).
pub(crate) fn select(
    t: &mut Table,
    anchor: Option<(usize, usize)>,
    lead: (usize, usize),
    cx: &mut Context<Table>,
) {
    let d = t.delegate_mut();
    let anchor = anchor.or(d.selection.map(|s| s.anchor)).unwrap_or(lead);
    d.selection = Some(Selection { anchor, lead });
    cx.notify();
}

fn reveal(t: &mut Table, cx: &mut Context<Table>) {
    let Some(sel) = t.delegate().selection else {
        return;
    };
    t.vertical_scroll_handle
        .scroll_to_item(sel.lead.0, ScrollStrategy::Nearest);
    t.scroll_to_col(sel.lead.1 + 1, cx);
}

pub(crate) fn select_range(
    t: &mut Table,
    anchor: (usize, usize),
    lead: (usize, usize),
    cx: &mut Context<Table>,
) {
    select(t, Some(anchor), lead, cx);
    reveal(t, cx);
}

pub(crate) fn select_cell(t: &mut Table, row: usize, col: usize, cx: &mut Context<Table>) {
    select(t, Some((row, col)), (row, col), cx);
    reveal(t, cx);
}

fn move_lead(t: &mut Table, d_row: isize, d_col: isize, extend: bool, cx: &mut Context<Table>) {
    let rows = t.delegate().source.row_count();
    let cols = t.delegate().data_cols();
    let lead = t.delegate().selection.map_or((0, 0), |s| s.lead);
    let row = lead.0.saturating_add_signed(d_row).min(rows - 1);
    let col = lead.1.saturating_add_signed(d_col).min(cols - 1);
    let anchor = if extend { None } else { Some((row, col)) };
    select(t, anchor, (row, col), cx);
    reveal(t, cx);
}

fn page_rows(t: &Table) -> isize {
    t.visible_range().rows().len().saturating_sub(1).max(1) as isize
}

pub(crate) fn start_edit(
    t: &mut Table,
    row: usize,
    col: usize,
    window: &mut Window,
    cx: &mut Context<Table>,
) {
    if t.delegate().editor.is_some() {
        return;
    }
    if t.delegate().source.columns()[col].primary_key {
        t.delegate_mut().status = "column is read-only".into();
        cx.notify();
        return;
    }
    let text = match t.delegate().value(row, col) {
        Cell::Text(text) => text.to_string(),
        _ => String::new(),
    };
    let state = cx.new(|cx| {
        TextareaState::new(window, cx)
            .rows(1)
            .submit_on_enter(true)
            .default_value(text)
    });
    let sub = cx.subscribe_in(
        &state,
        window,
        |t, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => {
                // The key's own newline reaches the field before this event does.
                if let Some(editor) = &t.delegate().editor {
                    let value = editor.state.read(cx).value();
                    if let Some(kept) = value.strip_suffix('\n') {
                        let kept = kept.to_owned();
                        editor
                            .state
                            .update(cx, |state, cx| state.set_value(kept, window, cx));
                    }
                }
                if commit_edit(t, window, cx) {
                    move_lead(t, 1, 0, false, cx);
                }
            }
            InputEvent::Blur => {
                commit_edit(t, window, cx);
            }
            _ => {}
        },
    );
    t.delegate_mut().editor = Some(Editor {
        row,
        col,
        state: state.clone(),
        _sub: sub,
    });
    window.on_next_frame(move |window, cx| {
        state.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
    });
    cx.notify();
}

/// Stores the editor text unless it equals the cell's value, closes the editor and returns focus to
/// the grid. Returns whether an editor was open.
pub(crate) fn commit_edit(t: &mut Table, window: &mut Window, cx: &mut Context<Table>) -> bool {
    let Some(editor) = t.delegate_mut().editor.take() else {
        return false;
    };
    let value = editor.state.read(cx).value().to_string();
    let d = t.delegate_mut();
    let unchanged = match d.value(editor.row, editor.col) {
        Cell::Text(text) => *text == *value,
        _ => value.is_empty(),
    };
    if !unchanged {
        d.stage(editor.row, editor.col, Some(value));
    }
    d.focus.clone().focus(window, cx);
    cx.notify();
    true
}

fn cancel_edit(t: &mut Table, window: &mut Window, cx: &mut Context<Table>) -> bool {
    let Some(editor) = t.delegate_mut().editor.take() else {
        return false;
    };
    drop(editor);
    t.delegate().focus.clone().focus(window, cx);
    cx.notify();
    true
}

fn copy(t: &mut Table, cx: &mut Context<Table>) {
    let d = t.delegate_mut();
    let Some(sel) = d.selection else {
        return;
    };
    let (rows, cols) = (sel.rows(), sel.cols());
    let count = rows.len() * cols.len();
    if count > COPY_LIMIT {
        d.status = format!("copy refused: {count} cells, limit {COPY_LIMIT}").into();
        cx.notify();
        return;
    }
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut line = Vec::with_capacity(cols.len());
        for col in cols.clone() {
            match d.value(row, col) {
                Cell::Loading => {
                    d.status = format!("copy refused: row {} not loaded", row + 1).into();
                    cx.notify();
                    return;
                }
                Cell::Null => line.push(None),
                Cell::Text(text) => line.push(Some(text.to_string())),
            }
        }
        out.push(line);
    }
    cx.write_to_clipboard(ClipboardItem::new_string(to_tsv(&out)));
    d.status = format!("copied {count} cells").into();
    cx.notify();
}

fn paste(t: &mut Table, cx: &mut Context<Table>) {
    let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
        return;
    };
    let d = t.delegate_mut();
    let Some(sel) = d.selection else {
        return;
    };
    let parsed = parse_delimited(&text);
    let (top, left) = (sel.rows().start, sel.cols().start);
    let (rows, cols) = (d.source.row_count(), d.data_cols());
    let (mut applied, mut clipped) = (0, 0);
    for (ri, fields) in parsed.iter().enumerate() {
        for (ci, field) in fields.iter().enumerate() {
            let (row, col) = (top + ri, left + ci);
            if row >= rows || col >= cols {
                clipped += 1;
                continue;
            }
            let info = &d.source.columns()[col];
            if info.primary_key {
                clipped += 1;
                continue;
            }
            let value = if field.is_empty() && info.nullable {
                None
            } else {
                Some(field.clone())
            };
            d.stage(row, col, value);
            applied += 1;
        }
    }
    d.status = format!("pasted {applied} cells, {clipped} clipped").into();
    cx.notify();
}

fn clear_cells(t: &mut Table, cx: &mut Context<Table>) {
    let d = t.delegate_mut();
    let Some(sel) = d.selection else {
        return;
    };
    let count = sel.rows().len() * sel.cols().len();
    if count > COPY_LIMIT {
        d.status = format!("clear refused: {count} cells, limit {COPY_LIMIT}").into();
        cx.notify();
        return;
    }
    for row in sel.rows() {
        for col in sel.cols() {
            let info = &d.source.columns()[col];
            if info.nullable && !info.primary_key {
                d.stage(row, col, None);
            }
        }
    }
    cx.notify();
}

impl TableDelegate for GridDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.source.row_count()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn fit_column(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<Table>,
    ) -> Option<Pixels> {
        let col = col_ix.checked_sub(1)?;
        let longest = self
            .visible
            .clone()
            .map(|row| match self.value(row, col) {
                Cell::Text(t) => display_text(&t).chars().count(),
                _ => 4,
            })
            .chain([self.source.columns()[col].name.chars().count()])
            .max()?;
        Some(px(self.text_width(longest)))
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<Table>,
    ) -> impl IntoElement {
        let name: SharedString = match col_ix.checked_sub(1) {
            Some(col) => self.source.columns()[col].name.clone(),
            None => SharedString::default(),
        };
        let id = format!("grid-header:{name}");
        let node = |text, color, font_size| Node {
            text,
            color,
            background: Some(self.palette.head),
            font_size,
            selected: false,
            ..Default::default()
        };
        // `DataTable` leaves `table_cell_padding().right` free for a sort icon, so the header's own
        // line is drawn that far outside the content box, at the column edge.
        let base = div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_between()
            .pl(self.pad)
            .font_family(self.data_font.clone())
            .text_size(self.head_size)
            .text_color(self.palette.fg)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(-SORT_ICON_SPACE)
                    .w(px(1.))
                    .bg(self.palette.border),
            );
        let Some(col) = col_ix.checked_sub(1) else {
            return base;
        };
        let info = &self.source.columns()[col];
        let rows = self.source.row_count();
        let label = hook::mark(
            div().relative().overflow_hidden().whitespace_nowrap(),
            format!("{id}/text"),
            node(name.clone(), self.palette.fg, self.head_size),
        )
        .child(info.name.clone());
        let base = base
            .child(label)
            .when(info.primary_key, |this| {
                this.child(
                    hook::mark(
                        div()
                            .relative()
                            .text_size(self.small_size)
                            .text_color(self.palette.dirty),
                        format!("{id}/badge"),
                        node("PK".into(), self.palette.dirty, self.small_size),
                    )
                    .child("PK"),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, ev: &MouseDownEvent, window, cx| {
                    commit_edit(t, window, cx);
                    t.delegate().focus.clone().focus(window, cx);
                    let anchor = if ev.modifiers.shift {
                        None
                    } else {
                        Some((0, col))
                    };
                    select(t, anchor, (rows - 1, col), cx);
                }),
            );
        hook::mark(base, id, node(name, self.palette.fg, self.head_size))
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<Table>,
    ) -> impl IntoElement {
        self.painted += 1;
        match col_ix.checked_sub(1) {
            None => self.gutter_cell(row_ix, cx),
            Some(col) => self.data_cell(row_ix, col, cx),
        }
    }

    fn visible_rows_changed(
        &mut self,
        visible_range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Table>,
    ) {
        self.visible = visible_range.clone();
        // Runs inside the table's own update; start the fetch once it returns.
        let table = cx.entity();
        cx.defer(move |cx| {
            table.update(cx, |t, cx| {
                crate::sidecar::visible_changed(t, visible_range, cx)
            });
        });
    }
}

pub struct GridView {
    table: Entity<Table>,
    focus: FocusHandle,
    status_bar: bool,
    _observe: Subscription,
}

impl GridView {
    pub fn new(table: Entity<Table>, status_bar: bool, cx: &mut Context<Self>) -> Self {
        let focus = table.read(cx).delegate().focus.clone();
        let observe = cx.observe(&table, |_, _, cx| cx.notify());
        Self {
            table,
            focus,
            status_bar,
            _observe: observe,
        }
    }

    pub fn table(&self) -> &Entity<Table> {
        &self.table
    }

    fn status(&self, cx: &App) -> String {
        let delegate = self.table.read(cx).delegate();
        let base = format!(
            "{} rows x {} columns",
            delegate.source.row_count(),
            delegate.source.columns().len()
        );
        let sel = delegate
            .selection
            .map(|s| format!(" | {} x {} selected", s.rows().len(), s.cols().len()));
        let note = delegate
            .source
            .problem()
            .map(|p| format!(" | sidecar error: {p}"))
            .or_else(|| (!delegate.status.is_empty()).then(|| format!(" | {}", delegate.status)));
        format!(
            "{base}{}{}",
            sel.unwrap_or_default(),
            note.unwrap_or_default()
        )
    }

    fn act(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Table, &mut Context<Table>)) {
        self.table.update(cx, |t, cx| {
            t.delegate_mut().status = SharedString::default();
            f(t, cx)
        });
    }
}

macro_rules! on {
    ($div:expr, $cx:expr, $action:ty, |$t:ident, $window:ident, $tcx:ident| $body:expr) => {
        $div.on_action(
            $cx.listener(|this: &mut GridView, _: &$action, $window, cx| {
                let _ = &$window;
                this.act(cx, |$t, $tcx| $body)
            }),
        )
    };
}

impl Render for GridView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = cx.global::<Tokens>();
        let palette = Palette::load(tokens);
        let row_h = px(tokens.px("row-height"));
        let status = self.status(cx);
        let bg = cx.theme().background;
        let _ = window;
        let root = div()
            .id("kira-grid")
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .track_focus(&self.focus)
            .key_context("KiraGrid");
        let root = on!(root, cx, MoveUp, |t, w, c| move_lead(t, -1, 0, false, c));
        let root = on!(root, cx, MoveDown, |t, w, c| move_lead(t, 1, 0, false, c));
        let root = on!(root, cx, MoveLeft, |t, w, c| move_lead(t, 0, -1, false, c));
        let root = on!(root, cx, MoveRight, |t, w, c| move_lead(t, 0, 1, false, c));
        let root = on!(root, cx, ExtendUp, |t, w, c| move_lead(t, -1, 0, true, c));
        let root = on!(root, cx, ExtendDown, |t, w, c| move_lead(t, 1, 0, true, c));
        let root = on!(root, cx, ExtendLeft, |t, w, c| move_lead(t, 0, -1, true, c));
        let root = on!(root, cx, ExtendRight, |t, w, c| move_lead(t, 0, 1, true, c));
        let root = on!(root, cx, FirstCol, |t, w, c| {
            let col = t.delegate().selection.map_or(0, |s| s.lead.1);
            move_lead(t, 0, -(col as isize), false, c)
        });
        let root = on!(root, cx, LastCol, |t, w, c| {
            let col = t.delegate().selection.map_or(0, |s| s.lead.1);
            let last = t.delegate().data_cols() - 1;
            move_lead(t, 0, (last - col) as isize, false, c)
        });
        let root = on!(root, cx, PageUp, |t, w, c| {
            let n = page_rows(t);
            move_lead(t, -n, 0, false, c)
        });
        let root = on!(root, cx, PageDown, |t, w, c| {
            let n = page_rows(t);
            move_lead(t, n, 0, false, c)
        });
        let root = on!(root, cx, SelectAll, |t, w, c| {
            let (rows, cols) = (t.delegate().source.row_count(), t.delegate().data_cols());
            select(t, Some((0, 0)), (rows - 1, cols - 1), c)
        });
        let root = on!(root, cx, Copy, |t, w, c| copy(t, c));
        let root = on!(root, cx, Paste, |t, w, c| paste(t, c));
        let root = on!(root, cx, ClearCells, |t, w, c| clear_cells(t, c));
        let root = on!(root, cx, StartEdit, |t, w, c| {
            if let Some(sel) = t.delegate().selection {
                start_edit(t, sel.lead.0, sel.lead.1, w, c)
            }
        });
        let root = on!(root, cx, EnterKey, |t, w, c| {
            if let Some(sel) = t.delegate().selection {
                start_edit(t, sel.lead.0, sel.lead.1, w, c)
            }
        });
        let root = on!(root, cx, EscapeKey, |t, w, c| {
            if cancel_edit(t, w, c) {
                return;
            }
            if let Some(sel) = t.delegate().selection {
                select(t, Some(sel.lead), sel.lead, c)
            }
        });
        let root = on!(root, cx, TabKey, |t, w, c| {
            commit_edit(t, w, c);
            move_lead(t, 0, 1, false, c)
        });
        let root = root
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_drag(cx)),
            );
        let viewport = hook::enabled().then(|| self.viewport_node(cx));
        let body = div().relative().flex_1().min_h_0().child(
            DataTable::new(&self.table)
                .with_size(Size::Size(row_h))
                .header_row_height(row_h + px(1.))
                .stripe(false)
                .bordered(false),
        );
        let body = match viewport {
            Some(node) => hook::mark(body, "grid-viewport", node),
            None => body,
        };
        hook::frame(root).child(body).when(self.status_bar, |this| {
            let node = Node {
                text: status.clone().into(),
                color: palette.subtle,
                background: Some(palette.chrome),
                font_size: px(tokens.px("t-sm")),
                selected: false,
                ..Default::default()
            };
            this.child(
                hook::mark(
                    div()
                        .relative()
                        .h(px(tokens.px("statusbar-h")))
                        .flex_none()
                        .flex()
                        .items_center()
                        .px(px(tokens.px("s-4")))
                        .bg(palette.chrome)
                        .text_size(px(tokens.px("t-sm")))
                        .text_color(palette.subtle),
                    "grid-status",
                    node,
                )
                .child(status),
            )
        })
    }
}

impl GridView {
    /// Box and scroll position of the body's scroll region, as of the last layout.
    fn viewport_node(&self, cx: &App) -> Node {
        let table = self.table.read(cx);
        let rows = table.vertical_scroll_handle.0.borrow().base_handle.clone();
        let cols = &table.horizontal_scroll_handle;
        let body = rows.bounds();
        let attrs = [
            ("x", body.origin.x),
            ("y", body.origin.y),
            ("width", body.size.width),
            ("height", body.size.height),
            ("scrollLeft", -cols.offset().x),
            ("scrollTop", -rows.offset().y),
            ("scrollWidth", body.size.width + cols.max_offset().x),
            ("scrollHeight", body.size.height + rows.max_offset().y),
        ];
        Node {
            attrs: attrs
                .into_iter()
                .map(|(name, value)| (name.into(), f32::from(value).to_string().into()))
                .collect(),
            ..Default::default()
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.table
            .update(cx, |t, _| t.delegate_mut().dragging = false);
    }
}
