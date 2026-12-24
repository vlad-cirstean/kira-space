//! What is selected, in data coordinates: rows from 0, columns in display order without the
//! gutter.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

/// One cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub row: u64,
    pub column: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Selection {
    #[default]
    None,
    /// A cell or a rectangle: `anchor` stays, `head` moves.
    Cells { anchor: Pos, head: Pos },
    /// Whole rows, from the gutter. `anchor` is where a Shift click extends from.
    Rows { rows: BTreeSet<u64>, anchor: u64 },
    /// Whole columns, from the header.
    Columns {
        columns: BTreeSet<usize>,
        anchor: usize,
    },
}

fn span<T: Ord + Copy>(a: T, b: T) -> RangeInclusive<T> {
    a.min(b)..=a.max(b)
}

impl Selection {
    pub fn cell(at: Pos) -> Self {
        Self::Cells {
            anchor: at,
            head: at,
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn contains(&self, at: Pos) -> bool {
        match self {
            Self::None => false,
            Self::Cells { anchor, head } => {
                span(anchor.row, head.row).contains(&at.row)
                    && span(anchor.column, head.column).contains(&at.column)
            }
            Self::Rows { rows, .. } => rows.contains(&at.row),
            Self::Columns { columns, .. } => columns.contains(&at.column),
        }
    }

    /// The cell that shows the focus ring and that keys move from.
    pub fn head(&self) -> Option<Pos> {
        match self {
            Self::None => None,
            Self::Cells { head, .. } => Some(*head),
            Self::Rows { anchor, .. } => Some(Pos {
                row: *anchor,
                column: 0,
            }),
            Self::Columns { anchor, .. } => Some(Pos {
                row: 0,
                column: *anchor,
            }),
        }
    }

    /// The same selection with rows renumbered; a range that loses an end is dropped.
    pub fn map_rows(&self, map: impl Fn(u64) -> Option<u64>) -> Self {
        let pos = |at: Pos| map(at.row).map(|row| Pos { row, ..at });
        match self {
            Self::None => Self::None,
            Self::Cells { anchor, head } => match (pos(*anchor), pos(*head)) {
                (Some(anchor), Some(head)) => Self::Cells { anchor, head },
                _ => Self::None,
            },
            Self::Rows { rows, anchor } => {
                let rows: BTreeSet<u64> = rows.iter().filter_map(|&row| map(row)).collect();
                match rows.first() {
                    Some(&first) => Self::Rows {
                        anchor: map(*anchor).unwrap_or(first),
                        rows,
                    },
                    None => Self::None,
                }
            }
            columns @ Self::Columns { .. } => columns.clone(),
        }
    }

    /// Moves the head, keeping the anchor when `extend`.
    pub fn move_to(&self, to: Pos, extend: bool) -> Self {
        match self {
            Self::Cells { anchor, .. } if extend => Self::Cells {
                anchor: *anchor,
                head: to,
            },
            _ => Self::cell(to),
        }
    }

    /// A gutter click: alone, with Shift a range, with the platform key a toggle.
    pub fn click_row(&self, row: u64, shift: bool, toggle: bool) -> Self {
        match self {
            Self::Rows { anchor, .. } if shift => Self::Rows {
                rows: span(*anchor, row).collect(),
                anchor: *anchor,
            },
            Self::Rows { rows, .. } if toggle => {
                let mut rows = rows.clone();
                if !rows.remove(&row) {
                    rows.insert(row);
                }
                if rows.is_empty() {
                    return Self::None;
                }
                Self::Rows { rows, anchor: row }
            }
            _ => Self::Rows {
                rows: BTreeSet::from([row]),
                anchor: row,
            },
        }
    }

    /// A header click, with the same modifiers as [`Self::click_row`].
    pub fn click_column(&self, column: usize, shift: bool, toggle: bool) -> Self {
        match self {
            Self::Columns { anchor, .. } if shift => Self::Columns {
                columns: span(*anchor, column).collect(),
                anchor: *anchor,
            },
            Self::Columns { columns, .. } if toggle => {
                let mut columns = columns.clone();
                if !columns.remove(&column) {
                    columns.insert(column);
                }
                if columns.is_empty() {
                    return Self::None;
                }
                Self::Columns {
                    columns,
                    anchor: column,
                }
            }
            _ => Self::Columns {
                columns: BTreeSet::from([column]),
                anchor: column,
            },
        }
    }

    /// The rows the selection touches, for row actions.
    pub fn rows(&self, row_count: u64) -> Vec<u64> {
        match self {
            Self::None => Vec::new(),
            Self::Cells { anchor, head } => span(anchor.row, head.row).collect(),
            Self::Rows { rows, .. } => rows.iter().copied().collect(),
            Self::Columns { .. } => (0..row_count).collect(),
        }
    }

    /// The columns it touches, of `column_count`.
    pub fn columns(&self, column_count: usize) -> Vec<usize> {
        match self {
            Self::None => Vec::new(),
            Self::Cells { anchor, head } => span(anchor.column, head.column).collect(),
            Self::Rows { .. } => (0..column_count).collect(),
            Self::Columns { columns, .. } => columns.iter().copied().collect(),
        }
    }
}
