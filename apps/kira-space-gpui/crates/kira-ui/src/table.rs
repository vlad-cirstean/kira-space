//! A plain table: a head row and body rows that share column widths, the web's `Table` family.
//! An editable or wide grid is `kira-grid` or `FieldTable`, not this. A list too long to draw
//! whole draws `table_head` and `table_line` over its own virtual list.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement as _, Pixels,
    Point, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled,
    Window, div, px,
};

use crate::ScrollThumbs as _;
use crate::controls::{DATA_FONT, MenuAt, Press, RowMenu as _, Tone, focus_for, pressable};
use crate::list::Roving;
use crate::mark::{Widget, mark, text};
use crate::style::{Density, FocusRing as _, KiraStyle as _, TextSize, Truncate};
use crate::tokens::{Colour, colours, lengths};

/// The fill and quiet small text of a head row, for a list that draws its own head.
pub fn column_heads() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .bg(colours::BG_ELEVATED.hsla())
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
}

/// How a column takes its width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ColumnWidth {
    /// Shares what the other columns leave.
    #[default]
    Grow,
    Fixed(Pixels),
    /// As wide as its widest text cell or title; an element cell counts only when measured.
    Content,
    /// The web's automatic layout: at least its content, and a share of the room left by it. For
    /// short cells that must not be cut; [`Self::Spread`] has no floor, for wrapping cells.
    Auto,
    /// Shares what the other columns leave in proportion to its widest text cell or title, as an
    /// HTML table's own layout does. Over rows drawn elsewhere it is [`Self::Grow`].
    Spread,
    /// A resolved [`Self::Spread`].
    Weighted(f32),
}

pub struct TableColumn {
    title: SharedString,
    width: ColumnWidth,
    max: Option<Pixels>,
    end: bool,
    wrap: bool,
    gutter: bool,
}

/// A column headed `title`.
pub fn table_column(title: impl Into<SharedString>) -> TableColumn {
    TableColumn {
        title: title.into(),
        width: ColumnWidth::Grow,
        max: None,
        end: false,
        wrap: false,
        gutter: false,
    }
}

impl TableColumn {
    #[must_use]
    pub fn width(mut self, width: ColumnWidth) -> Self {
        self.width = width;
        self
    }

    /// The column never grows past `max`; an `Auto` column weighs no more than `max`.
    #[must_use]
    pub fn max_width(mut self, max: Pixels) -> Self {
        self.max = Some(max);
        self
    }

    /// Sets the title and the cells against the right edge, as the web's number columns.
    #[must_use]
    pub fn align_end(mut self) -> Self {
        self.end = true;
        self
    }

    /// The row-number column of a data table: small quiet text on the head's fill.
    #[must_use]
    pub fn gutter(mut self) -> Self {
        self.gutter = true;
        self.end = true;
        self
    }

    /// Text cells break onto more lines and their row grows to hold them.
    #[must_use]
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}

enum CellContent {
    Text(SharedString),
    Data(SharedString),
    Element(AnyElement),
}

pub struct Cell {
    content: CellContent,
    testid: Option<SharedString>,
    tone: Option<Tone>,
    medium: bool,
    data_font: bool,
    ink: Option<Colour>,
    measured: Vec<(SharedString, Pixels)>,
    attrs: Vec<(&'static str, SharedString)>,
}

impl Cell {
    fn of(content: CellContent) -> Self {
        Self {
            content,
            testid: None,
            tone: None,
            medium: false,
            data_font: false,
            ink: None,
            measured: Vec::new(),
            attrs: Vec::new(),
        }
    }

    pub fn text(content: impl Into<SharedString>) -> Self {
        Self::of(CellContent::Text(content.into()))
    }

    /// Text that came from data: it draws in the data font.
    pub fn data(content: impl Into<SharedString>) -> Self {
        Self::of(CellContent::Data(content.into())).data_font()
    }

    pub fn element(element: impl IntoElement) -> Self {
        Self::of(CellContent::Element(element.into_any_element()))
    }

    /// The mark of the cell, in place of `table-cell`.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    /// Medium weight, as a total's row.
    #[must_use]
    pub fn medium(mut self) -> Self {
        self.medium = true;
        self
    }

    /// Draws an element cell in the data font too.
    #[must_use]
    pub fn data_font(mut self) -> Self {
        self.data_font = true;
        self
    }

    /// A text colour a status tone has no word for.
    #[must_use]
    pub fn ink(mut self, colour: Colour) -> Self {
        self.ink = Some(colour);
        self
    }

    /// What a measured column takes an element cell to be: `text` and `extra` beside it. Further
    /// calls add to it, one for each string the element draws.
    #[must_use]
    pub fn measured(mut self, text: impl Into<SharedString>, extra: Pixels) -> Self {
        self.measured.push((text.into(), extra));
        self
    }

    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// A `data-<name>` value on the cell's mark.
    #[must_use]
    pub fn attr(mut self, name: &'static str, value: impl Into<SharedString>) -> Self {
        self.attrs.push((name, value.into()));
        self
    }
}

pub struct TableRow {
    cells: Vec<Cell>,
    selected: bool,
    on_press: Option<Press>,
    on_menu: Option<MenuAt>,
    key: Option<SharedString>,
    testid: Option<SharedString>,
    name: Option<SharedString>,
    data: Vec<(&'static str, SharedString)>,
    /// The focus handle the table's `keys` hand this row.
    stop: Option<FocusHandle>,
}

pub fn table_row(cells: impl IntoIterator<Item = Cell>) -> TableRow {
    TableRow {
        cells: cells.into_iter().collect(),
        selected: false,
        on_press: None,
        on_menu: None,
        key: None,
        testid: None,
        name: None,
        data: Vec::new(),
        stop: None,
    }
}

impl TableRow {
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Reached by Tab and pressed by click, Enter or Space.
    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }

    /// The row's menu: a right click at the pointer, the menu key or Shift+F10 under the row.
    #[must_use]
    pub fn on_context_menu(
        mut self,
        open: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_menu = Some(Rc::new(open));
        self
    }

    /// Keeps the row's focus and hover state its own when rows come and go; its position otherwise.
    #[must_use]
    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// The mark of the row, in place of `table-row`.
    #[must_use]
    pub fn testid(mut self, testid: impl Into<SharedString>) -> Self {
        self.testid = Some(testid.into());
        self
    }

    /// The accessible name.
    #[must_use]
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// A `data-<name>` value on the row's mark.
    #[must_use]
    pub fn data(mut self, name: &'static str, value: impl Into<SharedString>) -> Self {
        self.data.push((name, value.into()));
        self
    }
}

#[derive(IntoElement)]
pub struct Table {
    testid: SharedString,
    columns: Vec<TableColumn>,
    rows: Vec<TableRow>,
    dividers: bool,
    fill: bool,
    headless: bool,
    density: Density,
    compact: bool,
    ruled: bool,
    row_height: Option<Pixels>,
    keys: Option<Roving>,
}

pub fn table(
    testid: impl Into<SharedString>,
    columns: impl IntoIterator<Item = TableColumn>,
) -> Table {
    Table {
        testid: testid.into(),
        columns: columns.into_iter().collect(),
        rows: Vec::new(),
        dividers: false,
        fill: false,
        headless: false,
        density: Density::Comfortable,
        compact: false,
        ruled: false,
        row_height: None,
        keys: None,
    }
}

impl Table {
    #[must_use]
    pub fn rows(mut self, rows: impl IntoIterator<Item = TableRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// Lines between columns, as the web's data tables have.
    #[must_use]
    pub fn dividers(mut self) -> Self {
        self.dividers = true;
        self
    }

    /// Rows alone, with no head row, as rows that continue a table above them.
    #[must_use]
    pub fn headless(mut self) -> Self {
        self.headless = true;
        self
    }

    /// Rows and head at the height of `density`.
    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// Small figures in a tooltip or popover: no head fill, rows as tall as their text.
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// A line under the head and between rows.
    #[must_use]
    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }

    /// Rows and head of `height`, where the table shows a row density.
    #[must_use]
    pub fn row_height(mut self, height: Pixels) -> Self {
        self.row_height = Some(height);
        self
    }

    /// Arrow, Home and End move the focus between rows, and one row is the Tab stop. `keys` lists
    /// the rows by their `key`.
    #[must_use]
    pub fn keys(mut self, keys: Roving) -> Self {
        self.keys = Some(keys);
        self
    }

    /// Takes the height its column leaves; the rows scroll under a head that stays.
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

/// The widest line of `content`; shaping takes one line at a time.
fn text_width(content: &SharedString, data: bool, size: TextSize, window: &mut Window) -> Pixels {
    let mut font = window.text_style().font();
    if data {
        font.family = DATA_FONT.into();
    }
    content
        .split('\n')
        .map(|line| {
            let run = gpui::TextRun {
                len: line.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = SharedString::from(line.to_owned());
            window
                .text_system()
                .shape_line(line, size.size(), &[run], None)
                .width
        })
        .fold(px(0.0), Pixels::max)
}

impl ColumnWidth {
    fn measured(self) -> bool {
        matches!(self, Self::Content | Self::Auto | Self::Spread)
    }
}

/// The widths of the content columns, in column order; the others keep their own.
fn resolve(
    columns: &[TableColumn],
    rows: &[TableRow],
    compact: bool,
    window: &mut Window,
) -> Vec<ColumnWidth> {
    let (pad, head) = if compact {
        (lengths::S_3, TextSize::Md)
    } else {
        (lengths::S_4, TextSize::Sm)
    };
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            if !column.width.measured() {
                return column.width;
            }
            let mut widest = text_width(&column.title, false, head, window);
            for row in rows {
                let Some(cell) = row.cells.get(at) else {
                    continue;
                };
                let mut measure = |value| text_width(value, cell.data_font, TextSize::Md, window);
                let width = match &cell.content {
                    _ if !cell.measured.is_empty() => cell
                        .measured
                        .iter()
                        .fold(px(0.0), |sum, (value, extra)| sum + measure(value) + *extra),
                    CellContent::Text(value) | CellContent::Data(value) => measure(value),
                    CellContent::Element(_) => continue,
                };
                widest = widest.max(width);
            }
            // The cell padding and the divider.
            let outer = widest.ceil() + px(pad) * 2.0 + px(lengths::BORDER_WIDTH);
            if column.width == ColumnWidth::Spread {
                ColumnWidth::Weighted(f32::from(outer))
            } else {
                ColumnWidth::Fixed(outer)
            }
        })
        .collect()
}

/// The head row over rows drawn elsewhere, as by a virtual list, over the same `columns`.
pub fn table_head(columns: impl IntoIterator<Item = TableColumn>) -> AnyElement {
    let columns: Vec<TableColumn> = columns.into_iter().collect();
    let slots = slots(&columns, columns.iter().map(|column| column.width), false);
    head_element(columns, &slots, Band::ROW, false)
}

/// One row over `columns` in the box a virtual list gives it. The host adds focus, role and marks.
/// A `Content` column grows: rows not drawn cannot be measured.
pub fn table_line(
    id: impl Into<SharedString>,
    columns: impl IntoIterator<Item = TableColumn>,
    cells: impl IntoIterator<Item = Cell>,
    selected: bool,
) -> Stateful<Div> {
    let columns: Vec<TableColumn> = columns.into_iter().collect();
    let slots = slots(&columns, columns.iter().map(|column| column.width), false);
    let line = div()
        .id(id.into())
        .flex()
        .items_center()
        .size_full()
        .children(
            cells
                .into_iter()
                .zip(slots)
                .map(|(cell, slot)| cell_element(cell, slot)),
        );
    row_fill(line, selected, true)
}

fn slots(
    columns: &[TableColumn],
    widths: impl IntoIterator<Item = ColumnWidth>,
    dividers: bool,
) -> Vec<Slot> {
    let count = columns.len();
    columns
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(at, (column, width))| {
            let share = column.width == ColumnWidth::Auto;
            // A shared column's cap bounds what its content weighs, not what it grows to, as
            // the web's `max-w` on a table cell. Content past it is the one sure cut.
            let (width, cut) = match (width, column.max) {
                (ColumnWidth::Fixed(width), Some(max)) if share => {
                    (ColumnWidth::Fixed(width.min(max)), width > max)
                }
                _ => (width, !share),
            };
            Slot {
                width,
                max: column.max.filter(|_| !share),
                end: column.end,
                wrap: column.wrap,
                share,
                cut,
                divider: dividers && at + 1 < count,
                gutter: column.gutter,
                compact: false,
            }
        })
        .collect()
}

fn head_element(
    columns: Vec<TableColumn>,
    slots: &[Slot],
    size: Band,
    compact: bool,
) -> AnyElement {
    let size = Band {
        grows: false,
        ..size
    };
    let head = band(div(), size)
        .when(!compact, |el| {
            el.bg(colours::BG_ELEVATED.hsla()).text_scale(TextSize::Sm)
        })
        .text_color(colours::FG_MUTED.hsla())
        .children(columns.into_iter().zip(slots).map(|(column, at)| {
            let title = div().min_w_0().child(text(column.title));
            let title = if at.cut {
                title.truncated(Truncate::End)
            } else {
                title.whitespace_nowrap().overflow_hidden()
            };
            let at = Slot {
                wrap: false,
                gutter: false,
                ..*at
            };
            mark("table-head", slot(at).child(title))
        }));
    mark("table-header", head).into_any_element()
}

/// The fill of a row: the selection, else the hover of one that answers a press.
fn row_fill<E: Styled + InteractiveElement + FluentBuilder>(
    row: E,
    selected: bool,
    interactive: bool,
) -> E {
    row.when(interactive && !selected, |el| {
        el.hover(|style| style.bg(colours::BG_INPUT.hsla()))
    })
    .when(selected, |el| el.bg(colours::SELECT.hsla()))
}

/// What one column does to every one of its cells.
#[derive(Clone, Copy)]
struct Slot {
    width: ColumnWidth,
    max: Option<Pixels>,
    end: bool,
    wrap: bool,
    /// The measured width is the floor and the weight of the column's share.
    share: bool,
    /// Text that does not fit ends in an ellipsis. Without it the edge clips: an ellipsis is
    /// shaped at every width the layout tries, and a shared column is tried below its text.
    cut: bool,
    divider: bool,
    gutter: bool,
    compact: bool,
}

fn slot(slot: Slot) -> gpui::Div {
    let el = div()
        .flex()
        .items_center()
        .h_full()
        .min_w_0()
        .px(px(if slot.compact {
            lengths::S_3
        } else {
            lengths::S_4
        }))
        .when(slot.gutter, |el| {
            el.bg(colours::BG_ELEVATED.hsla())
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
        })
        .when(slot.end, |el| el.justify_end())
        .when(slot.wrap, |el| el.py(px(lengths::S_2)))
        .when_some(slot.max, |el, max| el.max_w(max))
        .when(slot.divider, |el| el.border_r_1().edge());
    match slot.width {
        ColumnWidth::Fixed(width) if slot.share => {
            let mut el = el.flex_basis(width);
            el.style().flex_grow = Some(f32::from(width));
            el
        }
        ColumnWidth::Fixed(width) => el.flex_none().w(width),
        ColumnWidth::Grow | ColumnWidth::Content | ColumnWidth::Auto | ColumnWidth::Spread => {
            el.flex_1().flex_basis(px(0.0))
        }
        ColumnWidth::Weighted(weight) => {
            let mut el = el.flex_1().flex_basis(px(0.0));
            el.style().flex_grow = Some(weight);
            el
        }
    }
}

/// How tall a row is.
#[derive(Clone, Copy)]
struct Band {
    /// Wrapped text raises the row.
    grows: bool,
    /// As tall as its text.
    fits: bool,
    height: Pixels,
}

impl Band {
    const ROW: Self = Self {
        grows: false,
        fits: false,
        height: px(lengths::ROW_HEIGHT),
    };
}

fn band<E: Styled>(el: E, band: Band) -> E {
    let el = el.flex().flex_none().items_center().w_full();
    if band.fits {
        el
    } else if band.grows {
        el.min_h(band.height).items_stretch()
    } else {
        el.h(band.height)
    }
}

fn cell_element(cell: Cell, column: Slot) -> AnyElement {
    let data_font = cell.data_font;
    let value = |content: SharedString| {
        let el = div().min_w_0().child(text(content));
        if column.wrap {
            el
        } else if column.cut {
            el.truncated(Truncate::End)
        } else {
            el.whitespace_nowrap().overflow_hidden()
        }
    };
    let content = match cell.content {
        CellContent::Text(content) | CellContent::Data(content) => {
            value(content).into_any_element()
        }
        CellContent::Element(element) => element,
    };
    let el = slot(column)
        .when(cell.medium, |el| el.medium())
        .when_some(cell.tone, |el, tone| el.text_color(tone.colour().hsla()))
        .when_some(cell.ink, |el, ink| el.text_color(ink.hsla()))
        .when(data_font, |el| el.font_family(DATA_FONT))
        .child(content);
    let testid = cell.testid.unwrap_or_else(|| "table-cell".into());
    let mut marked = mark(testid, el);
    for (name, value) in cell.attrs {
        marked = marked.data(name, value);
    }
    if data_font {
        marked.font_data().into_any_element()
    } else {
        marked.into_any_element()
    }
}

fn row_element(
    row: TableRow,
    id: SharedString,
    slots: &[Slot],
    size: Band,
    ruled: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let selected = row.selected;
    let interactive = row.on_press.is_some() || row.on_menu.is_some();
    let focus = interactive.then(|| row.stop.unwrap_or_else(|| focus_for(&id, window, cx)));
    let base = match &focus {
        Some(focus) => pressable(id, focus, false, row.on_press),
        None => div().id(id),
    };
    let line = row_fill(band(base, size), selected, interactive)
        .role(Role::Row)
        .when(interactive, |el| el.aria_selected(selected))
        .when(ruled, |el| el.border_t_1().edge())
        .when(focus.is_some(), |el| el.focus_ring())
        .when_some(row.on_menu.zip(focus.clone()), |el, (open, focus)| {
            el.row_menu(&focus, open)
        })
        .when_some(row.name.clone(), |el, name| el.aria_label(name))
        .children(
            row.cells
                .into_iter()
                .zip(slots)
                .map(|(cell, slot)| cell_element(cell, *slot)),
        );
    let testid = row.testid.unwrap_or_else(|| "table-row".into());
    let mut marked = mark(testid, line).widget(Widget {
        role: Some(Role::Row),
        label: row.name,
        ..Widget::default()
    });
    if let Some(focus) = &focus {
        marked = marked.focus(focus);
    }
    if selected {
        marked = marked.selected(true);
    }
    for (name, value) in row.data {
        marked = marked.data(name, value);
    }
    marked.into_any_element()
}

impl RenderOnce for Table {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let compact = self.compact;
        let ruled = self.ruled;
        let widths = resolve(&self.columns, &self.rows, compact, window);
        let size = Band {
            grows: self.columns.iter().any(|column| column.wrap),
            fits: compact,
            height: px(lengths::ROW_HEIGHT),
        };
        let mut slots = slots(&self.columns, widths, self.dividers);
        for slot in &mut slots {
            slot.compact = compact;
        }
        let testid = self.testid;
        let density = self.density;
        let size = Band {
            height: self.row_height.unwrap_or(density.row_height()),
            ..size
        };
        let head = (!self.headless).then(|| head_element(self.columns, &slots, size, compact));
        let rows: Vec<AnyElement> = self
            .rows
            .into_iter()
            .enumerate()
            .map(|(index, mut row)| {
                let key = row.key.clone().unwrap_or_else(|| index.to_string().into());
                let id = SharedString::from(format!("{testid}-row-{key}"));
                row.stop = self.keys.as_ref().map(|keys| keys.stop(&key, cx));
                row_element(row, id, &slots, size, ruled, window, cx)
            })
            .collect();
        let body = div().flex().flex_col().w_full().min_w_0();
        let body = if self.fill {
            body.id(SharedString::from(format!("{testid}-body")))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows)
                .thumbs()
                .into_any_element()
        } else {
            body.children(rows).into_any_element()
        };
        let el = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .when(self.fill, |el| el.size_full().min_h_0())
            .when(!compact, |el| el.text_scale(TextSize::Md))
            .when_some(self.keys, |el, keys| {
                el.on_key_down(move |event, window, cx| keys.key_down(event, window, cx))
            })
            .children(head)
            .child(body);
        mark(testid, el).data("slot", "table")
    }
}
