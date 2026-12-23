//! The data grid.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_core as _;
use kira_i18n as _;
use kira_ui as _;
use serde_json as _;

mod clipboard;
pub mod layout;
mod selection;

pub use clipboard::{
    RowSnapshot, SqlWriter, columns_to_tsv, disambiguate_names, parse_delimited, rows_to_csv,
    rows_to_insert, rows_to_tsv, tsv_field,
};
pub use selection::{Pos, Selection};

use std::rc::Rc;

use gpui::{Context, EventEmitter, IntoElement, Pixels, Point, Render, SharedString, Window, div};

/// One column of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridColumn {
    pub key: SharedString,
    pub title: SharedString,
    /// The engine's type name, shown under the title.
    pub type_name: SharedString,
}

/// What one cell shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Already masked when `masked`: the grid never holds the value behind a mask.
    pub text: SharedString,
    pub null: bool,
    pub masked: bool,
}

/// The rows a grid draws. Only rows in view are asked for.
pub trait RowSource {
    fn columns(&self) -> &[GridColumn];
    fn row_count(&self) -> u64;
    fn cell(&self, row: u64, column: usize) -> Cell;
}

/// What the grid reports to its host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridEvent {
    /// Enter or a double click on a cell.
    Activate { row: u64, column: usize },
    /// The selection moved; `anchor` and `head` are (row, column).
    Selection {
        anchor: (u64, usize),
        head: (u64, usize),
    },
    Menu {
        row: u64,
        column: usize,
        at: Point<Pixels>,
    },
    /// The last rows came into view.
    NearEnd,
}

/// The grid over one row source.
pub struct GridView {
    source: Rc<dyn RowSource>,
}

impl EventEmitter<GridEvent> for GridView {}

impl GridView {
    pub fn new(source: Rc<dyn RowSource>) -> Self {
        Self { source }
    }

    pub fn source(&self) -> &Rc<dyn RowSource> {
        &self.source
    }

    pub fn set_source(&mut self, source: Rc<dyn RowSource>, cx: &mut Context<Self>) {
        self.source = source;
        cx.notify();
    }
}

impl Render for GridView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
