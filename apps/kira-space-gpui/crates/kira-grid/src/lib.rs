//! The data grid.

// Declared ahead of their first use: Cargo denies an unused dependency.

mod clipboard;
mod drag;
mod header;
pub mod layout;
mod rows;
mod scrollbar;
mod selection;
mod view;

pub use clipboard::{
    RowSnapshot, SqlWriter, columns_to_tsv, disambiguate_names, parse_delimited, rows_to_csv,
    rows_to_insert, rows_to_json, rows_to_tsv, tsv_field,
};
pub use rows::truncated_tip;
pub use selection::{Pos, Selection};
pub use view::{GridMarks, GridView, Metrics, drawn, metrics, natural_widths};

use gpui::{Pixels, Point, SharedString};
use kira_ui::overlay::tooltip::Attribute;
use kira_ui::tokens::{Colour, colours};

/// One column of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridColumn {
    pub key: SharedString,
    pub title: SharedString,
    /// The engine's type name, shown under the title.
    pub type_name: SharedString,
    /// What the header tip says under the title and type name.
    pub tip: Attribute,
}

/// What one cell shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Already masked when `masked`: the grid never holds the value behind a mask. May be a
    /// prefix of a long value.
    pub text: SharedString,
    pub null: bool,
    pub masked: bool,
    /// The engine cut the value at its cell limit.
    pub truncated: bool,
    /// Holds a staged, unsent value.
    pub staged: bool,
}

/// What a row's staged state is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowState {
    #[default]
    Clean,
    Edited,
    Deleted,
    Insert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMark {
    Primary,
    Foreign,
}

/// What a column header shows beside its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub sortable: bool,
    /// `(descending, position among the sort terms when there are several)`.
    pub sort: Option<(bool, Option<usize>)>,
    /// The key badge and its text.
    pub key: Option<(KeyMark, SharedString)>,
}

/// A cell's part in a search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Match {
    #[default]
    None,
    Found,
    Current,
}

/// The rows a grid draws. Only rows in view are asked for.
pub trait RowSource {
    fn columns(&self) -> &[GridColumn];
    fn row_count(&self) -> u64;
    fn cell(&self, row: u64, column: usize) -> Cell;

    /// The whole value a copy writes, `None` for NULL. Never the value behind a mask.
    fn copy_text(&self, row: u64, column: usize) -> Option<String> {
        let cell = self.cell(row, column);
        (!cell.null).then(|| cell.text.to_string())
    }

    fn header(&self, _column: usize) -> Header {
        Header::default()
    }

    fn row_state(&self, _row: u64) -> RowState {
        RowState::Clean
    }

    /// The record drawn at `row`; a filtered source skips records.
    fn record(&self, row: u64) -> u64 {
        row
    }

    /// The identity of a row staged for insert.
    fn insert_id(&self, _row: u64) -> Option<u64> {
        None
    }

    /// The row number the gutter shows.
    fn gutter(&self, row: u64) -> SharedString {
        (row + 1).to_string().into()
    }

    /// The cell carries a jump to a related row.
    fn nav(&self, _row: u64, _column: usize) -> Option<NavKind> {
        None
    }

    fn matched(&self, _row: u64, _column: usize) -> Match {
        Match::None
    }

    /// Text shown when there are no rows.
    fn empty(&self) -> Option<SharedString> {
        None
    }

    /// How a column's values are coloured and aligned.
    fn kind(&self, _column: usize) -> ColumnKind {
        ColumnKind::Text
    }
}

/// What the jump of a cell follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKind {
    /// A foreign key out of the row.
    Fk,
    /// References into the row's key.
    Pk,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnKind {
    #[default]
    Text,
    Number,
    Boolean,
    Temporal,
}

impl ColumnKind {
    /// The colour of a value of this kind, and of its name where a row names the column.
    pub fn ink(self) -> Colour {
        match self {
            Self::Number => colours::SYNTAX_NUMBER,
            Self::Boolean => colours::SYNTAX_KEYWORD,
            Self::Temporal => colours::SYNTAX_CONTROL,
            Self::Text => colours::FG,
        }
    }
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
    /// The header's context menu.
    HeaderMenu { column: usize, at: Point<Pixels> },
    /// The header's sort control; `additive` keeps the other sort terms.
    Sort { column: usize, additive: bool },
    /// A column was dragged to a new width: see [`GridView::widths_set`].
    Resized,
    /// A header was dragged onto another.
    Reorder { from: usize, to: usize },
    /// The jump button of a cell.
    Nav {
        row: u64,
        column: usize,
        at: Point<Pixels>,
    },
    /// Delete or Backspace on the selection.
    Clear,
    /// Cmd or Ctrl with Delete: the rows under the selection, whatever it spans.
    DeleteRows,
    /// Cmd or Ctrl with D: the rows under the selection.
    DuplicateRows,
    /// The paste key: the host reads the clipboard.
    Paste,
    /// The selection went to the clipboard.
    Copied,
    /// The last rows came into view.
    NearEnd,
}
