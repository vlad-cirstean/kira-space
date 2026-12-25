//! A plain table: a head row and body rows that share column widths, the web's `Table` family.
//! A virtualized or editable grid is `kira-grid` or `FieldTable`, not this.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::controls::{DATA_FONT, Press};
use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

/// How a column takes its width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ColumnWidth {
    /// Shares what the other columns leave.
    #[default]
    Grow,
    Fixed(Pixels),
    /// As wide as its widest text cell or title; an element cell is not measured.
    Content,
}

pub struct Column {
    title: SharedString,
    width: ColumnWidth,
}

/// A column headed `title`.
pub fn column(title: impl Into<SharedString>) -> Column {
    Column {
        title: title.into(),
        width: ColumnWidth::Grow,
    }
}

impl Column {
    #[must_use]
    pub fn width(mut self, width: ColumnWidth) -> Self {
        self.width = width;
        self
    }
}

pub enum Cell {
    Text(SharedString),
    /// Text that came from data: it draws in the data font.
    Data(SharedString),
    Element(AnyElement),
}

pub struct TableRow {
    cells: Vec<Cell>,
    selected: bool,
    on_press: Option<Press>,
}

pub fn table_row(cells: impl IntoIterator<Item = Cell>) -> TableRow {
    TableRow {
        cells: cells.into_iter().collect(),
        selected: false,
        on_press: None,
    }
}

impl TableRow {
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

#[derive(IntoElement)]
pub struct Table {
    testid: SharedString,
    columns: Vec<Column>,
    rows: Vec<TableRow>,
    dividers: bool,
}

pub fn table(testid: impl Into<SharedString>, columns: impl IntoIterator<Item = Column>) -> Table {
    Table {
        testid: testid.into(),
        columns: columns.into_iter().collect(),
        rows: Vec::new(),
        dividers: false,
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
}

fn text_width(content: &SharedString, data: bool, size: TextSize, window: &mut Window) -> Pixels {
    let mut font = window.text_style().font();
    if data {
        font.family = DATA_FONT.into();
    }
    let run = gpui::TextRun {
        len: content.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(content.clone(), size.size(), &[run], None)
        .width
}

/// The widths of the content columns, in column order; the others keep their own.
fn resolve(columns: &[Column], rows: &[TableRow], window: &mut Window) -> Vec<ColumnWidth> {
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            if column.width != ColumnWidth::Content {
                return column.width;
            }
            let mut widest = text_width(&column.title, false, TextSize::Sm, window);
            for row in rows {
                let width = match row.cells.get(at) {
                    Some(Cell::Text(value)) => text_width(value, false, TextSize::Md, window),
                    Some(Cell::Data(value)) => text_width(value, true, TextSize::Md, window),
                    _ => continue,
                };
                widest = widest.max(width);
            }
            // The cell padding and the divider.
            ColumnWidth::Fixed(widest.ceil() + px(lengths::S_4) * 2.0 + px(lengths::BORDER_WIDTH))
        })
        .collect()
}

fn slot(width: ColumnWidth, last: bool, dividers: bool) -> gpui::Div {
    let el = div()
        .flex()
        .items_center()
        .h_full()
        .min_w_0()
        .px(px(lengths::S_4))
        .when(dividers && !last, |el| el.border_r_1().edge());
    match width {
        ColumnWidth::Fixed(width) => el.flex_none().w(width),
        ColumnWidth::Grow | ColumnWidth::Content => el.flex_1().flex_basis(px(0.0)),
    }
}

fn band() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w_full()
        .h(px(lengths::ROW_HEIGHT))
}

impl RenderOnce for Table {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let widths = resolve(&self.columns, &self.rows, window);
        let count = self.columns.len();
        let dividers = self.dividers;
        let testid = self.testid;
        let head = band()
            .bg(colours::BG_ELEVATED.hsla())
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .children(self.columns.into_iter().zip(&widths).enumerate().map(
                |(at, (column, width))| {
                    let title = div().truncated(Truncate::End).child(text(column.title));
                    mark(
                        "table-head",
                        slot(*width, at + 1 == count, dividers).child(title),
                    )
                },
            ));
        let body = self.rows.into_iter().enumerate().map(|(index, row)| {
            let selected = row.selected;
            let cells =
                row.cells
                    .into_iter()
                    .zip(&widths)
                    .enumerate()
                    .map(|(at, (cell, width))| {
                        let value = |content: SharedString| {
                            div().truncated(Truncate::End).child(text(content))
                        };
                        let content = match cell {
                            Cell::Text(content) => value(content).into_any_element(),
                            Cell::Data(content) => {
                                value(content).font_family(DATA_FONT).into_any_element()
                            }
                            Cell::Element(element) => element,
                        };
                        mark(
                            "table-cell",
                            slot(*width, at + 1 == count, dividers).child(content),
                        )
                    });
            let line = band()
                .id(SharedString::from(format!("{testid}-row-{index}")))
                .when(!selected, |el| {
                    el.hover(|style| style.bg(colours::BG_INPUT.hsla()))
                })
                .when(selected, |el| el.bg(colours::SELECT.hsla()))
                .when_some(row.on_press, |el, press| {
                    el.on_click(move |_, window, cx| press(window, cx))
                })
                .children(cells);
            let marked = mark("table-row", line);
            if selected {
                marked.selected(true)
            } else {
                marked
            }
        });
        let body: Vec<_> = body.collect();
        let el = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .text_scale(TextSize::Md)
            .child(mark("table-header", head))
            .children(body);
        mark(testid, el).data("slot", "table")
    }
}
