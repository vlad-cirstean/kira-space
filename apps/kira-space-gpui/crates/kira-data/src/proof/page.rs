//! A step's JSON payload as the pages the console's grid and document list draw.

use kira_studio::page::{
    Chunk, ColumnDescriptor, DocumentPage, PagePosition, Strategy, TabularPage, TypeClass,
};
use serde_json::Value;

#[derive(Default)]
struct Column {
    data: Vec<u8>,
    offsets: Vec<u32>,
    nulls: Vec<u8>,
    rows: usize,
}

impl Column {
    fn push(&mut self, cell: Option<&str>) {
        if self.offsets.is_empty() {
            self.offsets.push(0);
        }
        if self.rows.is_multiple_of(8) {
            self.nulls.push(0);
        }
        match cell {
            Some(text) => self.data.extend_from_slice(text.as_bytes()),
            None => {
                if let Some(byte) = self.nulls.last_mut() {
                    *byte |= 1 << (self.rows % 8);
                }
            }
        }
        self.offsets
            .push(u32::try_from(self.data.len()).unwrap_or(u32::MAX));
        self.rows += 1;
    }

    fn chunk(mut self) -> Option<Chunk> {
        if self.offsets.is_empty() {
            self.offsets.push(0);
        }
        Chunk::new(self.data, self.offsets, self.nulls, Vec::new(), Vec::new()).ok()
    }
}

fn cell(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn position(rows: usize) -> PagePosition {
    PagePosition {
        offset: Some(0),
        page_size: rows as i64,
        has_more: false,
        next_token: None,
        prev_token: None,
        strategy: Strategy::Offset,
        truncated: false,
    }
}

fn type_class(data_type: &str) -> TypeClass {
    match data_type {
        "number" => TypeClass::Number,
        "boolean" => TypeClass::Boolean,
        "json" => TypeClass::Json,
        _ => TypeClass::Text,
    }
}

fn descriptor(name: &str, data_type: &str) -> ColumnDescriptor {
    ColumnDescriptor {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        type_class: type_class(data_type),
        nullable: true,
        is_primary_key: false,
        generated: false,
    }
}

fn tabular(columns: Vec<ColumnDescriptor>, cells: Vec<Column>, rows: usize) -> Option<TabularPage> {
    Some(TabularPage {
        chunks: cells
            .into_iter()
            .map(Column::chunk)
            .collect::<Option<_>>()?,
        columns,
        row_count: rows,
        position: position(rows),
        truncated_cells: 0,
        byte_size: 0.0,
        fetched_at: 0.0,
    })
}

/// `{columns: [{name, type}], rows: [[cell]]}`; `None` for another shape.
pub(super) fn table(data: &Value) -> Option<TabularPage> {
    let columns: Vec<ColumnDescriptor> = data["columns"]
        .as_array()?
        .iter()
        .map(|c| {
            Some(descriptor(
                c["name"].as_str()?,
                c["type"].as_str().unwrap_or_default(),
            ))
        })
        .collect::<Option<_>>()?;
    let rows = data["rows"].as_array()?;
    let mut cells: Vec<Column> = columns.iter().map(|_| Column::default()).collect();
    for row in rows {
        let row = row.as_array()?;
        for (i, column) in cells.iter_mut().enumerate() {
            column.push(row.get(i).and_then(cell).as_deref());
        }
    }
    tabular(columns, cells, rows.len())
}

/// `{entries: [{field, value}]}`.
pub(super) fn entries(data: &Value) -> Option<Vec<(String, String)>> {
    data["entries"]
        .as_array()?
        .iter()
        .map(|entry| {
            let value = cell(&entry["value"]).unwrap_or_default();
            Some((entry["field"].as_str()?.to_owned(), value))
        })
        .collect()
}

/// `{documents: [{id, body}]}`.
pub(super) fn documents(data: &Value) -> Option<DocumentPage> {
    let documents = data["documents"].as_array()?;
    let (mut ids, mut bodies) = (Column::default(), Column::default());
    for document in documents {
        ids.push(Some(&cell(&document["id"]).unwrap_or_default()));
        bodies.push(Some(&document["body"].to_string()));
    }
    Some(DocumentPage {
        position: position(documents.len()),
        ids: ids.chunk()?,
        bodies: bodies.chunk()?,
        row_count: documents.len(),
        byte_size: 0.0,
        fetched_at: 0.0,
    })
}
