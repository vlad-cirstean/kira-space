//! One drawn snapshot of a tab: the page in display column order with staged changes on top.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::SharedString;
use kira_grid::{
    Cell, ColumnKind, GridColumn, Header, KeyMark, Match, NavKind, RowSource, RowState,
};
use kira_studio::page::{TabularPage, TypeClass};
use kira_studio::pending::{Pending, RowIndex};
use kira_studio::search::Scan;
use kira_ui::overlay::tooltip::Attribute;
use kira_wire::model::SortSpec;

use super::privacy::Masks;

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

/// What the source draws over the page's own values.
#[derive(Default)]
pub(crate) struct Meta {
    pub(crate) tips: HashMap<String, Attribute>,
    pub(crate) sort: Option<SortSpec>,
    /// The headers offer no sort.
    pub(crate) unsorted: bool,
    pub(crate) foreign: Vec<String>,
    /// The badge texts of a primary and a foreign key column.
    pub(crate) badges: (SharedString, SharedString),
    /// Key columns that other tables reference.
    pub(crate) referenced: Vec<String>,
    pub(crate) masks: Option<Rc<Masks>>,
    /// The page rows shown, when a search filters them; inserted rows follow.
    pub(crate) shown: Option<Rc<Vec<usize>>>,
    /// Rows on the pages before this one.
    pub(crate) first_row: u64,
    pub(crate) scan: Option<Rc<RefCell<Scan>>>,
    /// Display position of the current match.
    pub(crate) current: Option<(usize, usize)>,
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

/// The page row, or insert past the page, at display position `at` of the shown list.
pub(super) fn shown_row(shown: Option<&[usize]>, page_rows: usize, at: usize) -> usize {
    match shown {
        Some(shown) => shown
            .get(at)
            .copied()
            .unwrap_or_else(|| page_rows + at.saturating_sub(shown.len())),
        None => at,
    }
}

/// The staged or loaded value of page column `source` in an existing or inserted row, `None` for
/// NULL. `staged` reads the edit of a page row by column name.
pub(super) fn cell_value<'a>(
    rows: &RowIndex,
    pending: &Pending,
    row: usize,
    source: usize,
    staged: impl FnOnce(&str) -> Option<&'a Option<String>>,
) -> Option<String> {
    let page = rows.page();
    let name = &page.columns.get(source)?.name;
    if let Some(at) = row.checked_sub(page.row_count) {
        let insert = pending.inserts().get(at)?;
        let found = insert.values.0.iter().find(|(n, _)| n == name);
        return found.and_then(|(_, v)| v.clone());
    }
    if let Some(value) = staged(name) {
        return value.clone();
    }
    let chunk = page.chunks.get(source)?;
    (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
}

pub(super) fn column_kind(class: TypeClass) -> ColumnKind {
    match class {
        TypeClass::Number => ColumnKind::Number,
        TypeClass::Boolean => ColumnKind::Boolean,
        TypeClass::Temporal => ColumnKind::Temporal,
        _ => ColumnKind::Text,
    }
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
                    tip: meta.tips.get(&column.name).cloned().unwrap_or_default(),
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

    /// The page row, or insert past the page, drawn at display row `at`.
    fn data_row(&self, at: u64) -> Option<usize> {
        let at = usize::try_from(at).ok()?;
        let shown = self.meta.shown.as_ref().map(|shown| shown.as_slice());
        Some(shown_row(shown, self.page_rows(), at))
    }

    /// The mask of `value` in `column`, when the preview hides it.
    fn masked(&self, column: usize, value: &str) -> Option<String> {
        self.meta.masks.as_ref()?.apply(self.name(column)?, value)
    }

    /// The staged or loaded value of an existing or inserted row, `None` for NULL.
    pub(crate) fn value(&self, row: usize, column: usize) -> Option<String> {
        let &source = self.order.get(column)?;
        cell_value(&self.rows, &self.pending, row, source, |name| {
            self.staged(row, name)
        })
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

    fn insert_id(&self, row: u64) -> Option<u64> {
        let at = self.data_row(row)?.checked_sub(self.page_rows())?;
        self.pending.inserts().get(at).map(|insert| insert.id)
    }

    fn gutter(&self, row: u64) -> SharedString {
        if self.insert_id(row).is_some() {
            return "+".into();
        }
        (self.meta.first_row + self.record(row) + 1)
            .to_string()
            .into()
    }

    fn record(&self, row: u64) -> u64 {
        let at = usize::try_from(row).unwrap_or(usize::MAX);
        let record = match &self.meta.shown {
            Some(shown) => shown
                .get(at)
                .copied()
                .unwrap_or_else(|| self.page_rows() + at.saturating_sub(shown.len())),
            None => at,
        };
        record as u64
    }

    fn row_count(&self) -> u64 {
        let loaded = self
            .meta
            .shown
            .as_ref()
            .map_or(self.page_rows(), |s| s.len());
        (loaded + self.pending.inserts().len()) as u64
    }

    fn cell(&self, row: u64, column: usize) -> Cell {
        let (Some(row), Some(&source)) = (self.data_row(row), self.order.get(column)) else {
            return Cell::default();
        };
        let page = self.rows.page();
        let loaded = row < page.row_count;
        let staged = loaded
            && self
                .name(column)
                .is_some_and(|name| self.staged(row, name).is_some());
        let chunk = page.chunks.get(source);
        let hidden = self
            .meta
            .masks
            .as_ref()
            .is_some_and(|m| self.name(column).is_some_and(|name| m.covers(name)));
        // A long loaded value is read as a prefix, never cloned whole for drawing. A masked one
        // is read whole, so the screen and a copy mask the same text.
        let text = match chunk {
            Some(chunk) if loaded && !staged && !hidden => {
                (!chunk.is_null(row)).then(|| chunk.prefix(row, CELL_BYTES).into_owned())
            }
            _ => self.value(row, column),
        };
        // An untouched insert cell is a blank input, not NULL.
        let null = loaded && text.is_none();
        let mut text = text.unwrap_or_default();
        let mask = (!staged).then(|| self.masked(column, &text)).flatten();
        let masked = mask.is_some() && !null;
        if let Some(mask) = mask {
            text = mask;
            text.truncate(text.floor_char_boundary(CELL_BYTES));
        }
        Cell {
            null,
            text: text.into(),
            masked,
            truncated: loaded && !staged && chunk.is_some_and(|c| c.is_truncated(row)),
            staged,
        }
    }

    fn copy_text(&self, row: u64, column: usize) -> Option<String> {
        let value = self.value(self.data_row(row)?, column)?;
        Some(self.masked(column, &value).unwrap_or(value))
    }

    fn nav(&self, row: u64, column: usize) -> Option<NavKind> {
        let name = self.name(column)?;
        let foreign = self.meta.foreign.iter().any(|c| c == name);
        if !foreign && !self.meta.referenced.iter().any(|c| c == name) {
            return None;
        }
        let row = self.data_row(row)?;
        if row >= self.page_rows() {
            return None;
        }
        // A NULL links to nothing.
        self.value(row, column)?;
        Some(if foreign { NavKind::Fk } else { NavKind::Pk })
    }

    fn kind(&self, column: usize) -> ColumnKind {
        self.descriptor(column)
            .map_or(ColumnKind::Text, |c| column_kind(c.type_class))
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
            sortable: !self.meta.unsorted,
            sort,
            key: if described.is_primary_key {
                Some((KeyMark::Primary, self.meta.badges.0.clone()))
            } else {
                let foreign = self.meta.foreign.contains(&described.name);
                foreign.then(|| (KeyMark::Foreign, self.meta.badges.1.clone()))
            },
        }
    }

    fn matched(&self, row: u64, column: usize) -> Match {
        let (Some(scan), Some(data), Some(&source)) =
            (&self.meta.scan, self.data_row(row), self.order.get(column))
        else {
            return Match::None;
        };
        if self.meta.current == usize::try_from(row).ok().map(|row| (row, column)) {
            Match::Current
        } else if scan.borrow().has(data, source) {
            Match::Found
        } else {
            Match::None
        }
    }

    fn row_state(&self, row: u64) -> RowState {
        let Some(row) = self.data_row(row) else {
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
        // A search that filters every row away says so itself.
        self.meta.shown.is_none().then(|| self.empty.clone())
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::proof::table;

    fn page(names: &[String]) -> TabularPage {
        let columns: Vec<_> = names.iter().map(|name| json!({ "name": name })).collect();
        table(&json!({ "columns": columns, "rows": [] })).unwrap()
    }

    #[test]
    fn a_stored_order_is_merged_with_the_page_columns() {
        let names = |list: &[&str]| list.iter().map(|&n| n.to_owned()).collect::<Vec<_>>();
        let drawn = |columns: &[&str], stored: &[&str]| {
            let page = page(&names(columns));
            column_order(&page, &names(stored))
                .into_iter()
                .map(|at| page.columns[at].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(drawn(&["a", "b", "c"], &[]), names(&["a", "b", "c"]));
        // A column the page no longer has is dropped.
        assert_eq!(
            drawn(&["a", "b", "c"], &["c", "gone", "a"]),
            names(&["c", "a", "b"])
        );
        // New columns follow, in the page's order.
        assert_eq!(
            drawn(&["a", "b", "c", "d"], &["c", "a"]),
            names(&["c", "a", "b", "d"])
        );
    }

    #[test]
    fn filtered_and_inserted_rows_map_to_their_page_rows() {
        let rows: Vec<_> = (0..10).map(|n| json!([n.to_string()])).collect();
        let page = table(&json!({ "columns": [{ "name": "a" }], "rows": rows })).unwrap();
        let mut pending = Pending::default();
        let ids = [pending.add_insert(["a"]), pending.add_insert(["a"])];
        let source = |shown: Option<Vec<usize>>| {
            PageSource::new(
                Rc::new(RowIndex::new(Rc::new(page.clone()), None)),
                vec![0],
                pending.clone(),
                Meta {
                    shown: shown.map(Rc::new),
                    ..Meta::default()
                },
                SharedString::default(),
            )
        };
        let mapped = |source: &PageSource| {
            (0..source.row_count())
                .map(|at| (source.record(at), source.insert_id(at)))
                .collect::<Vec<_>>()
        };
        let inserted = [(10, Some(ids[0])), (11, Some(ids[1]))];

        let plain: Vec<_> = (0..10).map(|row| (row, None)).chain(inserted).collect();
        assert_eq!(mapped(&source(None)), plain);
        // Inserted rows follow the filtered ones and keep the rows past the page.
        let mut filtered = vec![(3, None), (7, None), (9, None)];
        filtered.extend(inserted);
        assert_eq!(mapped(&source(Some(vec![3, 7, 9]))), filtered);
        assert_eq!(mapped(&source(Some(Vec::new()))), inserted);
    }
}
