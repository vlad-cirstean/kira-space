//! Staged row edits of one tab, in memory only. An edit or delete is keyed by the row's primary
//! key, not its position, so it survives paging, sorting, filtering and refresh.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use kira_i18n::collate::natural_cmp;
use kira_wire::RowValues;
use kira_wire::model::MutationRowOp;

use crate::page::{TabularPage, TypeClass};

/// Canonical row identity: the key's columns in natural order with their values.
pub fn row_key_id(key: &RowValues) -> String {
    let mut pairs: Vec<&(String, Option<String>)> = key.0.iter().collect();
    pairs.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    serde_json::to_string(&pairs).unwrap_or_default()
}

fn get<'a>(values: &'a RowValues, name: &str) -> Option<&'a Option<String>> {
    values.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
}

fn set(values: &mut RowValues, name: &str, value: Option<String>) {
    match values.0.iter_mut().find(|(n, _)| n == name) {
        Some(slot) => slot.1 = value,
        None => values.0.push((name.to_owned(), value)),
    }
}

fn remove(values: &mut RowValues, name: &str) {
    values.0.retain(|(n, _)| n != name);
}

/// Displayed text compares reliably in a `WHERE` only for these.
fn guarded(class: TypeClass) -> bool {
    matches!(
        class,
        TypeClass::Number | TypeClass::Text | TypeClass::Boolean | TypeClass::Temporal
    )
}

/// The row keys of one loaded page.
pub struct RowIndex {
    page: Rc<TabularPage>,
    keys: Vec<Option<(String, RowValues)>>,
    by_id: HashMap<String, usize>,
}

impl RowIndex {
    /// `full_key` is the table's whole primary key when known: a page that misses a part of it
    /// cannot address a row.
    pub fn new(page: Rc<TabularPage>, full_key: Option<&[String]>) -> Self {
        let parts: Vec<usize> = (0..page.columns.len())
            .filter(|&c| page.columns[c].is_primary_key)
            .collect();
        let complete = !parts.is_empty()
            && full_key.is_none_or(|full| {
                full.iter()
                    .all(|name| parts.iter().any(|&c| &page.columns[c].name == name))
            });
        let keys: Vec<Option<(String, RowValues)>> = (0..page.row_count)
            .map(|row| {
                complete.then(|| {
                    let key = RowValues(
                        parts
                            .iter()
                            .map(|&c| (page.columns[c].name.clone(), loaded_text(&page, row, c)))
                            .collect(),
                    );
                    (row_key_id(&key), key)
                })
            })
            .collect();
        let by_id = keys
            .iter()
            .enumerate()
            .filter_map(|(row, key)| key.as_ref().map(|(id, _)| (id.clone(), row)))
            .collect();
        Self { page, keys, by_id }
    }

    pub fn page(&self) -> &Rc<TabularPage> {
        &self.page
    }

    /// Whether rows of this page can be addressed at all.
    pub fn has_primary_key(&self) -> bool {
        self.keys.first().is_none_or(Option::is_some)
            && self.page.columns.iter().any(|c| c.is_primary_key)
    }

    fn key(&self, row: usize) -> Option<&(String, RowValues)> {
        self.keys.get(row)?.as_ref()
    }

    /// The identity of `row`, to find the same record in another read.
    pub fn id_of(&self, row: usize) -> Option<&str> {
        self.key(row).map(|(id, _)| id.as_str())
    }

    pub fn row_of(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    fn column(&self, name: &str) -> Option<usize> {
        self.page.columns.iter().position(|c| c.name == name)
    }

    /// The loaded text of a cell, `None` for NULL.
    fn loaded(&self, row: usize, column: usize) -> Option<String> {
        loaded_text(&self.page, row, column)
    }

    fn truncated(&self, row: usize, column: usize) -> bool {
        self.page
            .chunks
            .get(column)
            .is_some_and(|c| c.is_truncated(row))
    }

    /// The loaded values a delete or overwrite check compares.
    fn guard(&self, row: usize) -> RowValues {
        RowValues(
            (0..self.page.columns.len())
                .filter(|&c| guarded(self.page.columns[c].type_class) && !self.truncated(row, c))
                .map(|c| (self.page.columns[c].name.clone(), self.loaded(row, c)))
                .collect(),
        )
    }
}

fn loaded_text(page: &TabularPage, row: usize, column: usize) -> Option<String> {
    let chunk = page.chunks.get(column)?;
    (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub key: RowValues,
    pub changes: RowValues,
    /// The page value of each column when first staged.
    pub original: RowValues,
    /// The guarded part of `original`, so the server can refuse a changed row.
    pub expect: RowValues,
}

impl Edit {
    fn of(key: &RowValues) -> Self {
        Self {
            key: key.clone(),
            changes: RowValues::default(),
            original: RowValues::default(),
            expect: RowValues::default(),
        }
    }

    fn record(&mut self, rows: &RowIndex, row: usize, column: &str, value: Option<String>) {
        let Some(col) = rows.column(column) else {
            return;
        };
        if get(&self.original, column).is_none() {
            let loaded = rows.loaded(row, col);
            set(&mut self.original, column, loaded.clone());
            if !rows.truncated(row, col) && guarded(rows.page.columns[col].type_class) {
                set(&mut self.expect, column, loaded);
            }
        }
        if get(&self.original, column) == Some(&value) {
            remove(&mut self.changes, column);
            remove(&mut self.original, column);
            remove(&mut self.expect, column);
            return;
        }
        set(&mut self.changes, column, value);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Delete {
    pub key: RowValues,
    pub expect: RowValues,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Insert {
    /// Local identity, never sent.
    pub id: u64,
    pub values: RowValues,
}

/// One staged cell, for the preview's changes view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellDiff {
    pub id: String,
    pub key_label: String,
    pub column: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// The staged changes of one tab. Edits and deletes keep their staging order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pending {
    edits: Vec<(String, Edit)>,
    deletes: Vec<(String, Delete)>,
    inserts: Vec<Insert>,
    next_insert: u64,
}

/// The staged changes that fall on the current page, by row.
#[derive(Debug, Default)]
pub struct OnPage<'a> {
    pub edits: HashMap<usize, &'a RowValues>,
    pub deletes: HashSet<usize>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.deletes.is_empty() && self.inserts.is_empty()
    }

    pub fn len(&self) -> usize {
        self.edits.len() + self.deletes.len() + self.inserts.len()
    }

    pub fn inserts(&self) -> &[Insert] {
        &self.inserts
    }

    fn edit(&self, id: &str) -> Option<&Edit> {
        self.edits.iter().find(|(i, _)| i == id).map(|(_, e)| e)
    }

    fn deleted(&self, id: &str) -> bool {
        self.deletes.iter().any(|(i, _)| i == id)
    }

    pub fn is_deleted(&self, rows: &RowIndex, row: usize) -> bool {
        rows.key(row).is_some_and(|(id, _)| self.deleted(id))
    }

    /// The staged value of a cell: `Some(None)` is a staged NULL.
    pub fn staged(&self, rows: &RowIndex, row: usize, column: &str) -> Option<&Option<String>> {
        let (id, _) = rows.key(row)?;
        get(&self.edit(id)?.changes, column)
    }

    /// The loaded value of a cell that has a staged one.
    pub fn original(&self, rows: &RowIndex, row: usize, column: &str) -> Option<&Option<String>> {
        let (id, _) = rows.key(row)?;
        let edit = self.edit(id)?;
        get(&edit.changes, column)?;
        get(&edit.original, column)
    }

    pub fn row_changed(&self, rows: &RowIndex, row: usize) -> bool {
        rows.key(row)
            .is_some_and(|(id, _)| self.deleted(id) || self.edit(id).is_some())
    }

    pub fn on_page<'a>(&'a self, rows: &RowIndex) -> OnPage<'a> {
        let mut out = OnPage::default();
        for (id, edit) in &self.edits {
            if let Some(row) = rows.row_of(id) {
                out.edits.insert(row, &edit.changes);
            }
        }
        for (id, _) in &self.deletes {
            if let Some(row) = rows.row_of(id) {
                out.deletes.insert(row);
            }
        }
        out
    }

    /// Staged edits and deletes whose rows the page does not show.
    pub fn off_page(&self, rows: &RowIndex) -> usize {
        let on = self.on_page(rows);
        self.edits.len() + self.deletes.len() - on.edits.len() - on.deletes.len()
    }

    /// Stages `value` for a cell; a value equal to the loaded one is no change.
    pub fn stage(&mut self, rows: &RowIndex, row: usize, column: &str, value: Option<String>) {
        let Some((id, key)) = rows.key(row) else {
            return;
        };
        // A row marked for delete is not independently editable.
        if self.deleted(id) {
            return;
        }
        let at = self.edits.iter().position(|(i, _)| i == id);
        let mut edit = at.map_or_else(|| Edit::of(key), |at| self.edits[at].1.clone());
        edit.record(rows, row, column, value);
        match at {
            Some(at) if edit.changes.0.is_empty() => {
                self.edits.remove(at);
            }
            Some(at) => self.edits[at].1 = edit,
            None if edit.changes.0.is_empty() => {}
            None => self.edits.push((id.clone(), edit)),
        }
    }

    /// Stages NULL in `columns` of every row of `marked`, inserts included, in one pass.
    pub fn stage_nulls(&mut self, rows: &RowIndex, marked: &[usize], columns: &[String]) {
        let mut slots: HashMap<String, usize> = self
            .edits
            .iter()
            .enumerate()
            .map(|(at, (id, _))| (id.clone(), at))
            .collect();
        let deleted: HashSet<&str> = self.deletes.iter().map(|(id, _)| id.as_str()).collect();
        for &row in marked {
            if let Some(at) = row.checked_sub(rows.page.row_count) {
                if let Some(insert) = self.inserts.get_mut(at) {
                    columns
                        .iter()
                        .for_each(|c| set(&mut insert.values, c, None));
                }
                continue;
            }
            let Some((id, key)) = rows.key(row) else {
                continue;
            };
            if deleted.contains(id.as_str()) {
                continue;
            }
            let at = *slots.entry(id.clone()).or_insert_with(|| {
                self.edits.push((id.clone(), Edit::of(key)));
                self.edits.len() - 1
            });
            for column in columns {
                self.edits[at].1.record(rows, row, column, None);
            }
        }
        self.drop_unchanged();
    }

    /// Forgets the edits that put every value back as it was.
    fn drop_unchanged(&mut self) {
        self.edits.retain(|(_, e)| !e.changes.0.is_empty());
    }

    pub fn revert_row(&mut self, rows: &RowIndex, row: usize) {
        if let Some((id, _)) = rows.key(row) {
            self.edits.retain(|(i, _)| i != id);
            self.deletes.retain(|(i, _)| i != id);
        }
    }

    pub fn delete(&mut self, rows: &RowIndex, marked: &[usize]) {
        for &row in marked {
            let Some((id, key)) = rows.key(row) else {
                continue;
            };
            self.edits.retain(|(i, _)| i != id);
            let delete = Delete {
                key: key.clone(),
                expect: rows.guard(row),
            };
            // Marking again guards what the user sees now, not what the first mark saw.
            match self.deletes.iter_mut().find(|(i, _)| i == id) {
                Some(held) => held.1 = delete,
                None => self.deletes.push((id.clone(), delete)),
            }
        }
    }

    /// A new row with each column NULL.
    pub fn add_insert<'a>(&mut self, columns: impl IntoIterator<Item = &'a str>) -> u64 {
        self.next_insert += 1;
        let values = RowValues(columns.into_iter().map(|c| (c.to_owned(), None)).collect());
        self.inserts.push(Insert {
            id: self.next_insert,
            values,
        });
        self.next_insert
    }

    pub fn set_insert(&mut self, id: u64, column: &str, value: Option<String>) {
        if let Some(insert) = self.inserts.iter_mut().find(|i| i.id == id) {
            set(&mut insert.values, column, value);
        }
    }

    pub fn discard_insert(&mut self, id: u64) {
        self.inserts.retain(|i| i.id != id);
    }

    /// A copy of a row as an insert: the key stays blank and generated columns are the server's.
    pub fn duplicate(&mut self, rows: &RowIndex, row: usize) -> u64 {
        let page = rows.page.clone();
        let copied = |c: &usize| {
            let column = &page.columns[*c];
            !column.is_primary_key && !column.generated
        };
        let columns: Vec<usize> = (0..page.columns.len()).filter(copied).collect();
        let id = self.add_insert(columns.iter().map(|&c| page.columns[c].name.as_str()));
        for c in columns {
            let name = &page.columns[c].name;
            if let Some(staged) = self.staged(rows, row, name).cloned() {
                if staged.is_some() {
                    self.set_insert(id, name, staged);
                }
            // A truncated cell holds only a prefix: staging it would corrupt the copy.
            } else if !rows.truncated(row, c)
                && let Some(text) = rows.loaded(row, c)
            {
                self.set_insert(id, name, Some(text));
            }
        }
        id
    }

    pub fn diffs(&self, null_text: &str) -> Vec<CellDiff> {
        let mut out = Vec::new();
        for (row_id, edit) in &self.edits {
            let mut key: Vec<_> = edit.key.0.iter().collect();
            key.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            let label = key
                .iter()
                .map(|(n, v)| format!("{n} = {}", v.as_deref().unwrap_or(null_text)))
                .collect::<Vec<_>>()
                .join(", ");
            for (column, after) in &edit.changes.0 {
                out.push(CellDiff {
                    id: format!("{row_id}\0{column}"),
                    key_label: label.clone(),
                    column: column.clone(),
                    before: get(&edit.original, column).cloned().flatten(),
                    after: after.clone(),
                });
            }
        }
        out
    }

    /// The operations in the order the adapter runs them. `guard` adds loaded values so the server
    /// refuses a row that changed; the preview and a confirmed overwrite go without.
    pub fn plan(&self, guard: bool) -> Vec<MutationRowOp> {
        let expect = |values: RowValues| (guard && !values.0.is_empty()).then_some(values);
        let op = |kind: &str| MutationRowOp {
            kind: kind.to_owned(),
            key: None,
            changes: None,
            values: None,
            expect: None,
        };
        let deletes = self.deletes.iter().map(|(_, d)| MutationRowOp {
            key: Some(d.key.clone()),
            expect: expect(d.expect.clone()),
            ..op("delete")
        });
        let updates = self.edits.iter().map(|(_, e)| {
            let columns = e
                .changes
                .0
                .iter()
                .filter_map(|(c, _)| get(&e.expect, c).map(|v| (c.clone(), v.clone())))
                .collect();
            MutationRowOp {
                key: Some(e.key.clone()),
                changes: Some(e.changes.clone()),
                expect: expect(RowValues(columns)),
                ..op("update")
            }
        });
        let inserts = self.inserts.iter().map(|i| MutationRowOp {
            values: Some(i.values.clone()),
            ..op("insert")
        });
        deletes.chain(updates).chain(inserts).collect()
    }

    /// Clears what a reload shows as saved, and lists what it cannot show.
    pub fn settle(&mut self, rows: &RowIndex) -> Verdict {
        let mut verdict = Verdict::default();
        let server = |row: usize, column: &str| -> Option<Option<String>> {
            let col = rows.column(column)?;
            (!rows.truncated(row, col)).then(|| rows.loaded(row, col))
        };
        self.edits.retain(|(id, edit)| {
            let Some(row) = rows.row_of(id) else {
                verdict.unresolved.edits.push(id.clone());
                return true;
            };
            let holds = |wanted: &RowValues| {
                edit.changes
                    .0
                    .iter()
                    .all(|(c, _)| server(row, c).as_ref() == get(wanted, c))
            };
            if holds(&edit.changes) {
                verdict.applied += 1;
                return false;
            }
            // Loaded values: the commit did not reach it. Other text is a concurrent change.
            if holds(&edit.original) {
                verdict.not_applied += 1;
            }
            true
        });
        for (id, _) in &self.deletes {
            match rows.row_of(id) {
                Some(_) => verdict.not_applied += 1,
                None => verdict.unresolved.deletes.push(id.clone()),
            }
        }
        // An insert is known stored only when it names its whole key and the page holds that row.
        let key_names: Vec<&str> = rows
            .page
            .columns
            .iter()
            .filter(|c| c.is_primary_key)
            .map(|c| c.name.as_str())
            .collect();
        self.inserts.retain(|insert| {
            let stored = stored_row(rows, &key_names, &insert.values).is_some_and(|row| {
                insert
                    .values
                    .0
                    .iter()
                    .all(|(c, v)| v.is_none() || server(row, c).is_none_or(|text| text == *v))
            });
            if stored {
                verdict.applied += 1;
            } else {
                verdict.unresolved.inserts.push(insert.id);
            }
            !stored
        });
        verdict
    }

    pub fn drop_unresolved(&mut self, unresolved: &Unresolved) {
        self.edits.retain(|(id, _)| !unresolved.edits.contains(id));
        self.deletes
            .retain(|(id, _)| !unresolved.deletes.contains(id));
        self.inserts.retain(|i| !unresolved.inserts.contains(&i.id));
    }

    /// Stages pasted rows at `target`, adding rows past the page; answers the insert rows used.
    pub fn paste(
        &mut self,
        rows: &RowIndex,
        columns: &[String],
        target: &PasteTarget,
        parsed: &[Vec<String>],
    ) {
        let page = rows.page.clone();
        let described = |name: &str| page.columns.iter().find(|c| c.name == name);
        let insert_columns: Vec<&str> = columns
            .iter()
            .filter(|name| !described(name).is_some_and(|c| c.generated))
            .map(String::as_str)
            .collect();
        let mut added: HashMap<usize, u64> = HashMap::new();
        for (index, cells) in parsed.iter().enumerate() {
            let Some(row) = target.row(index) else {
                continue;
            };
            let insert = (row >= page.row_count).then(|| {
                *added.entry(row).or_insert_with(|| {
                    self.inserts
                        .get(row - page.row_count)
                        .map(|i| i.id)
                        .unwrap_or_else(|| self.add_insert(insert_columns.iter().copied()))
                })
            });
            for (offset, text) in cells.iter().enumerate() {
                let Some(name) = columns.get(target.start_column + offset) else {
                    continue;
                };
                let Some(column) = described(name) else {
                    continue;
                };
                // Generated columns are the server's: an update into one is refused at commit.
                if column.generated {
                    continue;
                }
                // TSV cannot spell NULL: an empty field is NULL where the column takes one.
                let value = (!text.is_empty() || !column.nullable).then(|| text.clone());
                match insert {
                    Some(id) => self.set_insert(id, name, value),
                    None => self.stage(rows, row, name, value),
                }
            }
        }
    }
}

fn stored_row(rows: &RowIndex, key_names: &[&str], values: &RowValues) -> Option<usize> {
    if key_names.is_empty() {
        return None;
    }
    let mut key = RowValues::default();
    for name in key_names {
        let value = get(values, name)?.clone()?;
        key.0.push(((*name).to_owned(), Some(value)));
    }
    rows.row_of(&row_key_id(&key))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unresolved {
    pub edits: Vec<String>,
    pub deletes: Vec<String>,
    pub inserts: Vec<u64>,
}

impl Unresolved {
    pub fn len(&self) -> usize {
        self.edits.len() + self.deletes.len() + self.inserts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// Rows the server already holds in their staged form.
    pub applied: usize,
    /// Rows still holding their loaded values.
    pub not_applied: usize,
    pub unresolved: Unresolved,
}

impl Verdict {
    /// Whether the unresolved changes stay staged: `None` when only the user can say.
    pub fn keep_unresolved(&self) -> Option<bool> {
        if self.unresolved.is_empty() {
            return Some(true);
        }
        match (self.applied, self.not_applied) {
            (applied, 0) if applied > 0 => Some(false),
            (0, not_applied) if not_applied > 0 => Some(true),
            _ => None,
        }
    }
}

/// Where pasted rows land.
#[derive(Clone, Debug)]
pub struct PasteTarget {
    pub start_column: usize,
    /// The page row of each pasted row in order; past them, rows continue from `next`.
    rows: Vec<usize>,
    next: usize,
}

impl PasteTarget {
    /// A block from a cell: `shown` lists the page rows in view order, so a filtered row is
    /// never written.
    pub fn block(row: usize, column: usize, shown: Option<&[usize]>, page_rows: usize) -> Self {
        let rows = match shown {
            Some(shown) => shown.iter().copied().skip_while(|&r| r != row).collect(),
            None => (row..page_rows).collect(),
        };
        Self {
            start_column: column,
            rows,
            // A block that starts in a new row goes on from there.
            next: row.max(page_rows),
        }
    }

    /// Whole selected rows, then new ones.
    pub fn rows(mut selected: Vec<usize>, page_rows: usize) -> Self {
        selected.sort_unstable();
        let next = selected
            .last()
            .map_or(page_rows, |&l| (l + 1).max(page_rows));
        Self {
            start_column: 0,
            rows: selected,
            next,
        }
    }

    fn row(&self, index: usize) -> Option<usize> {
        Some(
            self.rows
                .get(index)
                .copied()
                .unwrap_or_else(|| self.next + index - self.rows.len()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{Chunk, ColumnDescriptor, PagePosition, Strategy};

    fn chunk(values: &[Option<&str>]) -> Chunk {
        let mut data = Vec::new();
        let mut offsets = vec![0];
        let mut nulls = vec![0u8; values.len().div_ceil(8)];
        for (row, value) in values.iter().enumerate() {
            match value {
                Some(text) => data.extend_from_slice(text.as_bytes()),
                None => nulls[row / 8] |= 1 << (row % 8),
            }
            offsets.push(u32::try_from(data.len()).unwrap());
        }
        Chunk::new(data, offsets, nulls, Vec::new(), Vec::new()).unwrap()
    }

    fn page(rows: &[(&str, Option<&str>)]) -> RowIndex {
        let column = |name: &str, is_primary_key| ColumnDescriptor {
            name: name.into(),
            data_type: "text".into(),
            type_class: TypeClass::Text,
            nullable: true,
            is_primary_key,
            generated: false,
        };
        let ids: Vec<_> = rows.iter().map(|r| Some(r.0)).collect();
        let names: Vec<_> = rows.iter().map(|r| r.1).collect();
        let page = TabularPage {
            columns: vec![column("id", true), column("name", false)],
            chunks: vec![chunk(&ids), chunk(&names)],
            row_count: rows.len(),
            position: PagePosition {
                offset: Some(0),
                page_size: 100,
                has_more: false,
                next_token: None,
                prev_token: None,
                strategy: Strategy::Offset,
                truncated: false,
            },
            truncated_cells: 0,
            byte_size: 0.0,
            fetched_at: 0.0,
        };
        RowIndex::new(Rc::new(page), None)
    }

    fn text(value: &str) -> Option<String> {
        Some(value.to_owned())
    }

    /// A staged change follows its key to another position and unstages when typed back.
    #[test]
    fn edits_follow_the_key_and_a_loaded_value_unstages() {
        let first = page(&[("1", Some("a")), ("2", None)]);
        let mut pending = Pending::default();
        pending.stage(&first, 1, "name", text("b"));
        let moved = page(&[("2", None), ("1", Some("a"))]);
        assert_eq!(pending.staged(&moved, 0, "name"), Some(&text("b")));
        assert_eq!(pending.original(&moved, 0, "name"), Some(&None));
        let plan = pending.plan(true);
        assert_eq!(plan[0].expect, Some(RowValues(vec![("name".into(), None)])));
        assert_eq!(pending.plan(false)[0].expect, None);
        pending.stage(&moved, 0, "name", None);
        assert!(pending.is_empty());
    }

    /// The reload after a lost reply drops what landed and keeps what did not.
    #[test]
    fn settling_drops_saved_rows_and_asks_only_when_mixed() {
        let before = page(&[("1", Some("a")), ("2", Some("b")), ("3", Some("c"))]);
        let mut pending = Pending::default();
        pending.stage(&before, 0, "name", text("z"));
        pending.stage(&before, 1, "name", text("y"));
        pending.delete(&before, &[2]);
        let after = page(&[("1", Some("z")), ("2", Some("b"))]);
        let verdict = pending.settle(&after);
        assert_eq!((verdict.applied, verdict.not_applied), (1, 1));
        assert_eq!(verdict.unresolved.deletes.len(), 1);
        assert_eq!(verdict.keep_unresolved(), None);
        pending.drop_unresolved(&verdict.unresolved);
        assert_eq!(pending.len(), 1);
    }

    /// Clearing many cells at once stages what clearing them one by one would.
    #[test]
    fn staging_nulls_skips_deleted_rows_and_unstages_loaded_nulls() {
        let rows = page(&[("1", Some("a")), ("2", None), ("3", Some("c"))]);
        let mut pending = Pending::default();
        pending.stage(&rows, 1, "name", text("b"));
        pending.delete(&rows, &[2]);
        pending.add_insert(["name"]);
        pending.stage_nulls(&rows, &[0, 1, 2, 3], &["name".to_owned()]);
        assert_eq!(pending.staged(&rows, 0, "name"), Some(&None));
        assert_eq!(pending.staged(&rows, 1, "name"), None);
        assert_eq!(pending.len(), 3);
    }

    /// A paste from a new row goes on into the rows after it, never back to the first new one.
    #[test]
    fn paste_from_the_second_new_row_keeps_the_first() {
        let rows = page(&[("1", Some("a"))]);
        let columns = vec!["id".to_owned(), "name".to_owned()];
        let mut pending = Pending::default();
        pending.add_insert(["name"]);
        pending.add_insert(["name"]);
        let target = PasteTarget::block(2, 1, None, 1);
        pending.paste(
            &rows,
            &columns,
            &target,
            &[vec!["x".into()], vec!["y".into()]],
        );
        let names: Vec<_> = pending
            .inserts()
            .iter()
            .map(|i| get(&i.values, "name").cloned().flatten())
            .collect();
        assert_eq!(names, [None, text("x"), text("y")]);
    }

    /// A paste runs past the page into new rows, and an empty field is NULL.
    #[test]
    fn paste_extends_past_the_page() {
        let rows = page(&[("1", Some("a"))]);
        let columns = vec!["id".to_owned(), "name".to_owned()];
        let mut pending = Pending::default();
        let target = PasteTarget::block(0, 1, None, 1);
        pending.paste(
            &rows,
            &columns,
            &target,
            &[vec![String::new()], vec!["n".into()]],
        );
        assert_eq!(pending.staged(&rows, 0, "name"), Some(&None));
        assert_eq!(pending.inserts().len(), 1);
        assert_eq!(get(&pending.inserts()[0].values, "name"), Some(&text("n")));
    }
}
