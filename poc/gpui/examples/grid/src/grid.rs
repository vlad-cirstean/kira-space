use std::ops::Range;

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    ActiveTheme, Sizable, Size,
    table::{Column, DataTable, TableDelegate, TableState},
};
use harness::Tokens;

use crate::source::{Cell, Source};

const GUTTER_W: f32 = 56.0;
const MIN_COL_W: f32 = 64.0;
const FIRST_COL_W: f32 = 96.0;
const MAX_COL_W: f32 = 480.0;
const SAMPLE_ROWS: usize = 50;
const MAX_TEXT_CHARS: usize = 2_000;
/// Advance of the data font in em; the width estimate for autofit.
const MONO_ADVANCE: f32 = 0.6;

#[derive(Clone, Copy)]
pub struct Palette {
    pub fg: gpui::Rgba,
    pub subtle: gpui::Rgba,
    pub border: gpui::Rgba,
    pub select: gpui::Rgba,
    pub edge: gpui::Rgba,
    pub focus: gpui::Rgba,
    pub dirty: gpui::Rgba,
    pub chrome: gpui::Rgba,
}

impl Palette {
    pub fn load(tokens: &Tokens) -> Self {
        Self {
            fg: tokens.color("fg"),
            subtle: tokens.color("fg-subtle"),
            border: tokens.color("border"),
            select: tokens.color("select"),
            edge: tokens.color("select-edge"),
            focus: tokens.color("focus"),
            dirty: tokens.color("warn"),
            chrome: tokens.color("bg-chrome"),
        }
    }
}

/// Text a cell paints: line breaks as one space, cut at 2,000 characters.
pub fn display_text(text: &str) -> SharedString {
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
    pad: Pixels,
    visible: Range<usize>,
}

impl GridDelegate {
    pub fn new(source: Source, tokens: &Tokens, data_font: SharedString) -> Self {
        let font_size = px(tokens.px("t-md"));
        let mut this = Self {
            source,
            columns: Vec::new(),
            palette: Palette::load(tokens),
            data_font,
            font_size,
            pad: px(tokens.px("s-4")),
            visible: 0..0,
        };
        this.columns = this.build_columns();
        this
    }

    fn text_width(&self, chars: usize) -> f32 {
        chars as f32 * f32::from(self.font_size) * MONO_ADVANCE + f32::from(self.pad) * 2.0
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
            if info.numeric {
                column.text_right()
            } else {
                column
            }
        });
        std::iter::once(gutter).chain(data).collect()
    }

    fn cell_div(&self, numeric: bool) -> Div {
        div()
            .size_full()
            .flex()
            .items_center()
            .px(self.pad)
            .border_r_1()
            .border_color(self.palette.border)
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(self.data_font.clone())
            .text_size(self.font_size)
            .text_color(self.palette.fg)
            .when(numeric, |this| this.justify_end())
    }

    fn data_cell(&self, row: usize, col: usize) -> AnyElement {
        let numeric = self.source.columns()[col].numeric;
        let base = self.cell_div(numeric);
        match self.source.cell(row, col) {
            Cell::Loading => base
                .text_color(self.palette.subtle)
                .child("…")
                .into_any_element(),
            Cell::Null => base
                .text_color(self.palette.subtle)
                .italic()
                .child("NULL")
                .into_any_element(),
            Cell::Text(text) => base.child(display_text(&text)).into_any_element(),
        }
    }

    fn gutter_cell(&self, row: usize) -> AnyElement {
        self.cell_div(true)
            .text_color(self.palette.subtle)
            .child((row + 1).to_string())
            .into_any_element()
    }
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
        _: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        let col = col_ix.checked_sub(1)?;
        let longest = self
            .visible
            .clone()
            .map(|row| match self.source.cell(row, col) {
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
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let base = div()
            .size_full()
            .flex()
            .items_center()
            .px(self.pad)
            .border_r_1()
            .border_color(self.palette.border)
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(self.data_font.clone())
            .text_size(self.font_size)
            .text_color(self.palette.fg);
        match col_ix.checked_sub(1) {
            None => base,
            Some(col) => {
                let info = &self.source.columns()[col];
                base.when(info.numeric, |this| this.justify_end())
                    .child(info.name.clone())
            }
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        match col_ix.checked_sub(1) {
            None => self.gutter_cell(row_ix),
            Some(col) => self.data_cell(row_ix, col),
        }
    }

    fn visible_rows_changed(
        &mut self,
        visible_range: Range<usize>,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        self.visible = visible_range;
    }
}

pub struct GridView {
    table: Entity<TableState<GridDelegate>>,
    focus: FocusHandle,
}

impl GridView {
    pub fn new(table: Entity<TableState<GridDelegate>>, cx: &mut Context<Self>) -> Self {
        Self {
            table,
            focus: cx.focus_handle(),
        }
    }

    pub fn table(&self) -> &Entity<TableState<GridDelegate>> {
        &self.table
    }

    fn status(&self, cx: &App) -> String {
        let delegate = self.table.read(cx).delegate();
        format!(
            "{} rows x {} columns",
            delegate.source.row_count(),
            delegate.source.columns().len()
        )
    }
}

impl Render for GridView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = cx.global::<Tokens>();
        let palette = Palette::load(tokens);
        let row_h = px(tokens.px("row-height"));
        let status = self.status(cx);
        let bg = cx.theme().background;
        div()
            .id("kira-grid")
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .track_focus(&self.focus)
            .key_context("KiraGrid")
            .child(
                div().flex_1().min_h_0().child(
                    DataTable::new(&self.table)
                        .with_size(Size::Size(row_h))
                        .stripe(false)
                        .bordered(false),
                ),
            )
            .child(
                div()
                    .h(px(tokens.px("statusbar-h")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(tokens.px("s-4")))
                    .bg(palette.chrome)
                    .text_size(px(tokens.px("t-sm")))
                    .text_color(palette.subtle)
                    .child(status),
            )
    }
}
