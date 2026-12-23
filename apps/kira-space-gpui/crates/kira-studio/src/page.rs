//! Result pages: columns as packed buffers, no per-row object. NULL and the empty string share
//! equal offsets, so only the bitset tells them apart.

use std::borrow::Cow;

/// The engine's type family of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeClass {
    Number,
    Text,
    Boolean,
    Temporal,
    Binary,
    Json,
    Other,
}

impl TypeClass {
    pub fn name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Text => "text",
            Self::Boolean => "boolean",
            Self::Temporal => "temporal",
            Self::Binary => "binary",
            Self::Json => "json",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnDescriptor {
    pub name: String,
    pub data_type: String,
    pub type_class: TypeClass,
    pub nullable: bool,
    pub is_primary_key: bool,
    /// The server refuses an explicit value, so inserts skip it.
    pub generated: bool,
}

/// One column of one page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    data: Vec<u8>,
    offsets: Vec<u32>,
    nulls: Vec<u8>,
    /// Sorted rows whose text was cut at the engine's cell limit.
    truncated: Vec<u32>,
    /// Sorted rows whose text is base64 of bytes that are not UTF-8.
    binary: Vec<u32>,
}

/// Why a chunk's buffers cannot describe its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadChunk;

impl Chunk {
    pub fn new(
        data: Vec<u8>,
        offsets: Vec<u32>,
        nulls: Vec<u8>,
        truncated: Vec<u32>,
        binary: Vec<u32>,
    ) -> Result<Self, BadChunk> {
        let rows = offsets.len().checked_sub(1).ok_or(BadChunk)?;
        let ordered = offsets.windows(2).all(|pair| pair[0] <= pair[1]);
        let inside = offsets
            .last()
            .is_some_and(|&end| end as usize <= data.len());
        if !ordered || !inside || nulls.len() != rows.div_ceil(8) {
            return Err(BadChunk);
        }
        Ok(Self {
            data,
            offsets,
            nulls,
            truncated,
            binary,
        })
    }

    pub fn rows(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn is_null(&self, row: usize) -> bool {
        self.nulls
            .get(row / 8)
            .is_some_and(|byte| byte & (1 << (row % 8)) != 0)
    }

    pub fn bytes(&self, row: usize) -> &[u8] {
        match self.offsets.get(row..row + 2) {
            Some(&[start, end]) => &self.data[start as usize..end as usize],
            _ => &[],
        }
    }

    pub fn text(&self, row: usize) -> Cow<'_, str> {
        String::from_utf8_lossy(self.bytes(row))
    }

    /// At most `max` bytes of the cell, for width measurement; a split code point becomes U+FFFD.
    pub fn prefix(&self, row: usize, max: usize) -> Cow<'_, str> {
        let bytes = self.bytes(row);
        String::from_utf8_lossy(&bytes[..bytes.len().min(max)])
    }

    pub fn is_truncated(&self, row: usize) -> bool {
        u32::try_from(row).is_ok_and(|row| self.truncated.binary_search(&row).is_ok())
    }

    pub fn is_binary(&self, row: usize) -> bool {
        u32::try_from(row).is_ok_and(|row| self.binary.binary_search(&row).is_ok())
    }

    pub fn byte_size(&self) -> usize {
        self.data.len()
            + self.nulls.len()
            + 4 * (self.offsets.len() + self.truncated.len() + self.binary.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    Keyset,
    Offset,
    Cursor,
    OffsetWindow,
    Batch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePosition {
    /// Absolute row offset of an offset query; `None` for a keyset page.
    pub offset: Option<i64>,
    pub page_size: i64,
    pub has_more: bool,
    pub next_token: Option<String>,
    pub prev_token: Option<String>,
    pub strategy: Strategy,
    /// A console result stopped at the result cap.
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabularPage {
    pub columns: Vec<ColumnDescriptor>,
    /// One per column.
    pub chunks: Vec<Chunk>,
    pub row_count: usize,
    pub position: PagePosition,
    pub truncated_cells: i64,
    pub byte_size: f64,
    pub fetched_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocumentPage {
    pub position: PagePosition,
    pub ids: Chunk,
    pub bodies: Chunk,
    pub row_count: usize,
    pub byte_size: f64,
    pub fetched_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedisType {
    String,
    Hash,
    List,
    Set,
    Zset,
    Stream,
    Object,
}

/// One row per key element, or one row for a string.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyValuePage {
    pub position: PagePosition,
    pub redis_type: RedisType,
    pub ttl_ms: Option<f64>,
    pub memory_bytes: Option<f64>,
    pub fields: Chunk,
    pub values: Chunk,
    pub row_count: usize,
    pub byte_size: f64,
    pub fetched_at: f64,
}

/// One row per message.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamPage {
    pub position: PagePosition,
    pub keys: Chunk,
    pub headers: Chunk,
    pub attrs: Chunk,
    pub timestamps: Chunk,
    pub bodies: Chunk,
    pub row_count: usize,
    pub byte_size: f64,
    pub fetched_at: f64,
    pub visibility_timeout_seconds: Option<i32>,
    pub max_receive_count: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Tabular(TabularPage),
    Document(DocumentPage),
    KeyValue(KeyValuePage),
    Stream(Box<StreamPage>),
}

impl Page {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Tabular(_) => "tabular",
            Self::Document(_) => "document",
            Self::KeyValue(_) => "keyvalue",
            Self::Stream(_) => "stream",
        }
    }
}
