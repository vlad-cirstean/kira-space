//! The data grid.

// Declared ahead of their first use: Cargo denies an unused dependency.
use kira_core as _;
use kira_i18n as _;
use serde_json as _;

mod clipboard;
pub mod layout;
mod selection;
mod view;

pub use clipboard::{
    RowSnapshot, SqlWriter, columns_to_tsv, disambiguate_names, parse_delimited, rows_to_csv,
    rows_to_insert, rows_to_tsv, tsv_field,
};
pub use selection::{Pos, Selection};
pub use view::GridView;

use gpui::{Pixels, Point, SharedString};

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

    /// How a column's values are coloured and aligned.
    fn kind(&self, _column: usize) -> ColumnKind {
        ColumnKind::Text
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnKind {
    #[default]
    Text,
    Number,
    Boolean,
    Temporal,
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
