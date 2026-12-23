//! One drawn snapshot of a tab: the page in display column order with staged changes on top.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::SharedString;
use kira_grid::{Cell, ColumnKind, GridColumn, Header, KeyMark, RowSource, RowState};
use kira_studio::page::{TabularPage, TypeClass};
use kira_studio::pending::{Pending, RowIndex};
use kira_wire::model::SortSpec;

/// A drawn cell reads no more of a value than this.
const CELL_BYTES: usize = 8 * 1024;

/// The display columns: the user's order first, then anything it does not name.
pub(crate) fn column_order(page: &TabularPage, wanted: &[String]) -> Vec<usize> {
    let mut order: Vec<usize> = wanted
        .iter()
        .filter_map(|name| page.columns.iter().position(|c| &c.name == name))
        .collect();
    for column in 0..page.columns.len() {
        if !order.contains(&column) {
            order.push(column);
        }
    }
    order
}

/// What the header of a tab's columns shows beside the names.
#[derive(Default)]
pub(crate) struct Meta {
    pub(crate) sort: Option<SortSpec>,
    pub(crate) foreign: Vec<String>,
}

pub(crate) struct PageSource {
    rows: Rc<RowIndex>,
    order: Vec<usize>,
    columns: Vec<GridColumn>,
    pending: Pending,
    edits: HashMap<usize, Vec<(String, Option<String>)>>,
    deleted: Vec<usize>,
    meta: Meta,
    empty: SharedString,
}

impl PageSource {
    pub(crate) fn new(
        rows: Rc<RowIndex>,
        order: Vec<usize>,
        pending: Pending,
        meta: Meta,
        empty: SharedString,
    ) -> Self {
        let page = rows.page();
        let columns = order
            .iter()
            .map(|&c| {
                let column = &page.columns[c];
                GridColumn {
                    key: column.name.clone().into(),
                    title: column.name.clone().into(),
                    type_name: column.data_type.clone().into(),
                }
            })
            .collect();
        let on_page = pending.on_page(&rows);
        let edits = on_page
            .edits
            .into_iter()
            .map(|(row, values)| (row, values.0.clone()))
            .collect();
        let deleted = on_page.deletes.into_iter().collect();
        Self {
            rows,
            order,
            columns,
            pending,
            edits,
            deleted,
            meta,
            empty,
        }
    }

    pub(crate) fn page_rows(&self) -> usize {
        self.rows.page().row_count
    }

    /// The staged or loaded value of an existing or inserted row, `None` for NULL.
    pub(crate) fn value(&self, row: usize, column: usize) -> Option<String> {
        let page = self.rows.page();
        let &source = self.order.get(column)?;
        let name = &page.columns.get(source)?.name;
        if let Some(at) = row.checked_sub(page.row_count) {
            let insert = self.pending.inserts().get(at)?;
            return insert
                .values
                .0
                .iter()
                .find(|(n, _)| n == name)
                .and_then(|(_, v)| v.clone());
        }
        if let Some(value) = self.staged(row, name) {
            return value.clone();
        }
        let chunk = page.chunks.get(source)?;
        (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
    }

    fn staged(&self, row: usize, name: &str) -> Option<&Option<String>> {
        self.edits
            .get(&row)?
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v)
    }

    fn descriptor(&self, column: usize) -> Option<&kira_studio::page::ColumnDescriptor> {
        self.rows.page().columns.get(*self.order.get(column)?)
    }

    /// The column name shown at a display position.
    pub(crate) fn name(&self, column: usize) -> Option<&str> {
        self.descriptor(column).map(|c| c.name.as_str())
    }
}

impl RowSource for PageSource {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }

    fn row_count(&self) -> u64 {
        (self.page_rows() + self.pending.inserts().len()) as u64
    }

    fn cell(&self, row: u64, column: usize) -> Cell {
        let (Ok(row), Some(&source)) = (usize::try_from(row), self.order.get(column)) else {
            return Cell::default();
        };
        let page = self.rows.page();
        let loaded = row < page.row_count;
        let staged = loaded
            && self
                .name(column)
                .is_some_and(|name| self.staged(row, name).is_some());
        let chunk = page.chunks.get(source);
        // A long loaded value is read as a prefix, never cloned whole for drawing.
        let text = match chunk {
            Some(chunk) if loaded && !staged => {
                (!chunk.is_null(row)).then(|| chunk.prefix(row, CELL_BYTES).into_owned())
            }
            _ => self.value(row, column),
        };
        Cell {
            null: text.is_none(),
            text: text.unwrap_or_default().into(),
            masked: false,
            truncated: loaded && !staged && chunk.is_some_and(|c| c.is_truncated(row)),
            staged,
        }
    }

    fn copy_text(&self, row: u64, column: usize) -> Option<String> {
        self.value(usize::try_from(row).ok()?, column)
    }

    fn kind(&self, column: usize) -> ColumnKind {
        match self.descriptor(column).map(|c| c.type_class) {
            Some(TypeClass::Number) => ColumnKind::Number,
            Some(TypeClass::Boolean) => ColumnKind::Boolean,
            Some(TypeClass::Temporal) => ColumnKind::Temporal,
            _ => ColumnKind::Text,
        }
    }

    fn header(&self, column: usize) -> Header {
        let Some(described) = self.descriptor(column) else {
            return Header::default();
        };
        let terms = self.meta.sort.as_ref().map_or(&[][..], |s| &s.terms[..]);
        let sort = terms
            .iter()
            .position(|t| t.column == described.name)
            .map(|at| {
                let order = (terms.len() > 1).then_some(at + 1);
                (terms[at].direction == "desc", order)
            });
        Header {
            sortable: true,
            sort,
            key: if described.is_primary_key {
                Some(KeyMark::Primary)
            } else {
                self.meta
                    .foreign
                    .contains(&described.name)
                    .then_some(KeyMark::Foreign)
            },
        }
    }

    fn row_state(&self, row: u64) -> RowState {
        let Ok(row) = usize::try_from(row) else {
            return RowState::Clean;
        };
        if row >= self.page_rows() {
            RowState::Insert
        } else if self.deleted.contains(&row) {
            RowState::Deleted
        } else if self.edits.contains_key(&row) {
            RowState::Edited
        } else {
            RowState::Clean
        }
    }

    fn empty(&self) -> Option<SharedString> {
        Some(self.empty.clone())
    }
}

pub(crate) struct Empty;

impl RowSource for Empty {
    fn columns(&self) -> &[GridColumn] {
        &[]
    }

    fn row_count(&self) -> u64 {
        0
    }

    fn cell(&self, _: u64, _: usize) -> Cell {
        Cell::default()
    }
}
