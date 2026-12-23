//! One engine frame (flatbuffers, identifier `KIF1`). Every answer comes through [`decode`]; there
//! is no JSON fallback.

use kira_wire::wire_generated::wire as fb;
use serde_json::Value;

use crate::engine::EngineError;
use crate::page::{
    Chunk, ColumnDescriptor, DocumentPage, KeyValuePage, Page, PagePosition, RedisType, Strategy,
    StreamPage, TabularPage, TypeClass,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSource {
    Cache,
    Server,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transaction {
    Idle,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CacheStats {
    pub l2_bytes: f64,
    pub l2_budget_bytes: f64,
    pub l2_entries: i32,
    pub l2_hits: i32,
    pub l2_misses: i32,
    pub l3_entries: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    Empty,
    Read {
        page: Box<Page>,
        source: DataSource,
    },
    Count {
        value: f64,
        exact: bool,
        at: f64,
        stale: bool,
        source: DataSource,
    },
    Preview {
        statements: Vec<String>,
    },
    Mutate {
        affected_rows: i64,
    },
    Execute {
        pages: Vec<Page>,
        /// `None` when the engine does not report it.
        transaction: Option<Transaction>,
    },
    ObjectDownload {
        bytes: f64,
    },
    Ping {
        engine_pid: i32,
    },
    Cache(CacheStats),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    Response {
        id: i32,
        result: Result<Payload, EngineError>,
    },
    Event {
        topic: String,
        payload: Payload,
    },
}

/// Why a frame cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameError(pub String);

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "frame: {}", self.0)
    }
}

impl std::error::Error for FrameError {}

fn missing(what: &str) -> FrameError {
    FrameError(format!("{what} is missing"))
}

/// What a frame's header says, without reading its payload: the stream routes by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    Response(i32),
    Event,
}

fn root(bytes: &[u8]) -> Result<fb::Frame<'_>, FrameError> {
    if bytes.len() < 8 || !fb::frame_buffer_has_identifier(bytes) {
        return Err(FrameError("the KIF1 identifier is missing".into()));
    }
    fb::root_as_frame(bytes).map_err(|error| FrameError(error.to_string()))
}

pub fn head(bytes: &[u8]) -> Result<Head, FrameError> {
    let frame = root(bytes)?;
    Ok(match frame.kind() {
        fb::FrameKind::res => Head::Response(frame.id()),
        _ => Head::Event,
    })
}

pub fn decode(bytes: &[u8]) -> Result<Frame, FrameError> {
    let frame = root(bytes)?;
    if frame.kind() == fb::FrameKind::evt {
        let topic = frame.topic().ok_or_else(|| missing("the event's topic"))?;
        return Ok(Frame::Event {
            topic: topic.to_owned(),
            payload: payload(&frame)?,
        });
    }
    if frame.kind() != fb::FrameKind::res {
        return Err(FrameError(format!("unhandled kind {}", frame.kind().0)));
    }
    let id = frame.id();
    if frame.ok() {
        // A data operation has no client timeout, so an answer that cannot be read must fail it.
        let result = payload(&frame).map_err(|error| EngineError {
            code: String::new(),
            message: format!("frame: payload decode failed: {}", error.0),
            details: None,
        });
        return Ok(Frame::Response { id, result });
    }
    let error = frame.error().ok_or_else(|| missing("the error"))?;
    Ok(Frame::Response {
        id,
        result: Err(EngineError {
            code: error.code().unwrap_or_default().to_owned(),
            message: error.message().to_owned(),
            // Details are JSON text; unreadable text is dropped.
            details: error
                .details()
                .and_then(|text| serde_json::from_str::<Value>(text).ok()),
        }),
    })
}

fn count(value: i32) -> usize {
    usize::try_from(value).unwrap_or_default()
}

fn source(value: fb::Source) -> Result<DataSource, FrameError> {
    match value {
        fb::Source::cache => Ok(DataSource::Cache),
        fb::Source::server => Ok(DataSource::Server),
        other => Err(FrameError(format!("unknown source {}", other.0))),
    }
}

fn chunk(c: fb::Chunk<'_>) -> Result<Chunk, FrameError> {
    Chunk::new(
        c.data().bytes().to_vec(),
        c.offsets().iter().collect(),
        c.nulls().bytes().to_vec(),
        c.truncated().iter().collect(),
        c.binary().map(|v| v.iter().collect()).unwrap_or_default(),
    )
    .map_err(|_| FrameError("a chunk's buffers do not match".into()))
}

/// A chunk that holds exactly `rows` rows.
fn sized(c: fb::Chunk<'_>, rows: usize) -> Result<Chunk, FrameError> {
    let chunk = chunk(c)?;
    if chunk.rows() == rows {
        Ok(chunk)
    } else {
        Err(FrameError(format!(
            "a chunk holds {} rows, expected {rows}",
            chunk.rows()
        )))
    }
}

fn position(p: fb::PagePosition<'_>) -> Result<PagePosition, FrameError> {
    let strategy = match p.strategy() {
        fb::Strategy::keyset => Strategy::Keyset,
        fb::Strategy::offset => Strategy::Offset,
        fb::Strategy::cursor => Strategy::Cursor,
        fb::Strategy::offsetWindow => Strategy::OffsetWindow,
        fb::Strategy::batch => Strategy::Batch,
        other => return Err(FrameError(format!("unknown strategy {}", other.0))),
    };
    Ok(PagePosition {
        offset: p.offset().map(i64::from),
        page_size: i64::from(p.page_size()),
        has_more: p.has_more(),
        next_token: p.next_token().map(str::to_owned),
        prev_token: p.prev_token().map(str::to_owned),
        strategy,
        truncated: p.truncated(),
    })
}

fn type_class(value: fb::TypeClass) -> Result<TypeClass, FrameError> {
    Ok(match value {
        fb::TypeClass::number => TypeClass::Number,
        fb::TypeClass::text => TypeClass::Text,
        fb::TypeClass::boolean => TypeClass::Boolean,
        fb::TypeClass::temporal => TypeClass::Temporal,
        fb::TypeClass::binary => TypeClass::Binary,
        fb::TypeClass::json => TypeClass::Json,
        fb::TypeClass::other => TypeClass::Other,
        unknown => return Err(FrameError(format!("unknown type class {}", unknown.0))),
    })
}

fn tabular(page: fb::TabularPage<'_>) -> Result<TabularPage, FrameError> {
    let rows = count(page.row_count());
    let columns = page
        .columns()
        .iter()
        .map(|c| {
            Ok(ColumnDescriptor {
                name: c.name().to_owned(),
                data_type: c.data_type().to_owned(),
                type_class: type_class(c.type_class())?,
                nullable: c.nullable(),
                is_primary_key: c.is_primary_key(),
                generated: c.generated(),
            })
        })
        .collect::<Result<Vec<_>, FrameError>>()?;
    let chunks = page
        .chunks()
        .iter()
        .map(|c| sized(c, rows))
        .collect::<Result<Vec<_>, _>>()?;
    if chunks.len() != columns.len() {
        return Err(FrameError(format!(
            "{} chunks for {} columns",
            chunks.len(),
            columns.len()
        )));
    }
    Ok(TabularPage {
        columns,
        chunks,
        row_count: rows,
        position: position(page.position())?,
        truncated_cells: i64::from(page.truncated_cells()),
        byte_size: page.byte_size(),
        fetched_at: page.fetched_at(),
    })
}

fn document(page: fb::DocumentPage<'_>) -> Result<DocumentPage, FrameError> {
    let rows = count(page.row_count());
    Ok(DocumentPage {
        position: position(page.position())?,
        ids: sized(page.ids(), rows)?,
        bodies: sized(page.bodies(), rows)?,
        row_count: rows,
        byte_size: page.byte_size(),
        fetched_at: page.fetched_at(),
    })
}

fn key_value(page: fb::KeyValuePage<'_>) -> Result<KeyValuePage, FrameError> {
    let rows = count(page.row_count());
    let redis_type = match page.redis_type() {
        fb::RedisType::string_ => RedisType::String,
        fb::RedisType::hash => RedisType::Hash,
        fb::RedisType::list => RedisType::List,
        fb::RedisType::set_ => RedisType::Set,
        fb::RedisType::zset => RedisType::Zset,
        fb::RedisType::stream => RedisType::Stream,
        fb::RedisType::object => RedisType::Object,
        other => return Err(FrameError(format!("unknown redis type {}", other.0))),
    };
    Ok(KeyValuePage {
        position: position(page.position())?,
        redis_type,
        ttl_ms: page.ttl_ms(),
        memory_bytes: page.memory_bytes(),
        fields: sized(page.fields(), rows)?,
        values: sized(page.values(), rows)?,
        row_count: rows,
        byte_size: page.byte_size(),
        fetched_at: page.fetched_at(),
    })
}

fn stream(page: fb::StreamPage<'_>) -> Result<StreamPage, FrameError> {
    let rows = count(page.row_count());
    Ok(StreamPage {
        position: position(page.position())?,
        keys: sized(page.keys(), rows)?,
        headers: sized(page.headers(), rows)?,
        attrs: sized(page.attrs(), rows)?,
        timestamps: sized(page.timestamps(), rows)?,
        bodies: sized(page.bodies(), rows)?,
        row_count: rows,
        byte_size: page.byte_size(),
        fetched_at: page.fetched_at(),
        visibility_timeout_seconds: page.visibility_timeout_seconds(),
        max_receive_count: page.max_receive_count(),
    })
}

fn page(p: fb::Page<'_>) -> Result<Page, FrameError> {
    let kind = p.body_type();
    let body = match kind {
        fb::PageBody::TabularPage => p
            .body_as_tabular_page()
            .map(|b| tabular(b).map(Page::Tabular)),
        fb::PageBody::DocumentPage => p
            .body_as_document_page()
            .map(|b| document(b).map(Page::Document)),
        fb::PageBody::KeyValuePage => p
            .body_as_key_value_page()
            .map(|b| key_value(b).map(Page::KeyValue)),
        fb::PageBody::StreamPage => p
            .body_as_stream_page()
            .map(|b| stream(b).map(|page| Page::Stream(Box::new(page)))),
        other => return Err(FrameError(format!("unhandled page body {}", other.0))),
    };
    body.ok_or_else(|| missing("the page body"))?
}

fn payload(frame: &fb::Frame<'_>) -> Result<Payload, FrameError> {
    let kind = frame.payload_type();
    Ok(match kind {
        fb::Payload::NONE | fb::Payload::EmptyResponse => Payload::Empty,
        fb::Payload::ReadResponse => {
            let r = frame
                .payload_as_read_response()
                .ok_or_else(|| missing("ReadResponse"))?;
            Payload::Read {
                page: Box::new(page(r.page())?),
                source: source(r.source())?,
            }
        }
        fb::Payload::CountResponse => {
            let r = frame
                .payload_as_count_response()
                .ok_or_else(|| missing("CountResponse"))?;
            Payload::Count {
                value: r.value(),
                exact: r.exact(),
                at: r.at(),
                stale: r.stale(),
                source: source(r.source())?,
            }
        }
        fb::Payload::PreviewResponse => {
            let r = frame
                .payload_as_preview_response()
                .ok_or_else(|| missing("PreviewResponse"))?;
            Payload::Preview {
                statements: r.statements().iter().map(str::to_owned).collect(),
            }
        }
        fb::Payload::MutateResponse => {
            let r = frame
                .payload_as_mutate_response()
                .ok_or_else(|| missing("MutateResponse"))?;
            Payload::Mutate {
                affected_rows: i64::from(r.affected_rows()),
            }
        }
        fb::Payload::ExecuteResponse => {
            let r = frame
                .payload_as_execute_response()
                .ok_or_else(|| missing("ExecuteResponse"))?;
            Payload::Execute {
                pages: r.pages().iter().map(page).collect::<Result<Vec<_>, _>>()?,
                transaction: match r.transaction() {
                    1 => Some(Transaction::Idle),
                    2 => Some(Transaction::Open),
                    _ => None,
                },
            }
        }
        fb::Payload::ObjectDownloadResponse => {
            let r = frame
                .payload_as_object_download_response()
                .ok_or_else(|| missing("ObjectDownloadResponse"))?;
            Payload::ObjectDownload { bytes: r.bytes() }
        }
        fb::Payload::PingPayload => {
            let r = frame
                .payload_as_ping_payload()
                .ok_or_else(|| missing("PingPayload"))?;
            Payload::Ping {
                engine_pid: r.engine_pid(),
            }
        }
        fb::Payload::CacheStats => {
            let r = frame
                .payload_as_cache_stats()
                .ok_or_else(|| missing("CacheStats"))?;
            Payload::Cache(CacheStats {
                l2_bytes: r.l2_bytes(),
                l2_budget_bytes: r.l2_budget_bytes(),
                l2_entries: r.l2_entries(),
                l2_hits: r.l2_hits(),
                l2_misses: r.l2_misses(),
                l3_entries: r.l3_entries(),
            })
        }
        other => return Err(FrameError(format!("unhandled payload {}", other.0))),
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Frames the real Go encoder wrote (`adapterhost/golden_frames_test.go`).
    fn golden(name: &str) -> (Page, DataSource) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../kira-space/internal/adapterhost/testdata/frames")
            .join(format!("{name}.bin"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(head(&bytes), Ok(Head::Response(7)));
        match decode(&bytes) {
            Ok(Frame::Response {
                id: 7,
                result: Ok(Payload::Read { page, source }),
            }) => (*page, source),
            other => panic!("{name}: {other:?}"),
        }
    }

    fn column(chunk: &Chunk) -> Vec<Option<String>> {
        (0..chunk.rows())
            .map(|row| (!chunk.is_null(row)).then(|| chunk.text(row).into_owned()))
            .collect()
    }

    fn some(values: [Option<&str>; 3]) -> Vec<Option<String>> {
        values.map(|v| v.map(str::to_owned)).to_vec()
    }

    #[test]
    fn tabular_keyset_keeps_null_empty_and_truncated_apart() {
        let (Page::Tabular(page), _) = golden("tabular-keyset") else {
            panic!("not tabular")
        };
        let columns: Vec<_> = page
            .columns
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.type_class,
                    c.is_primary_key,
                    c.nullable,
                    c.generated,
                )
            })
            .collect();
        assert_eq!(
            columns,
            [
                ("id", TypeClass::Number, true, false, false),
                ("note", TypeClass::Text, false, true, false),
                ("doc", TypeClass::Json, false, true, true),
            ]
        );
        assert_eq!(
            column(&page.chunks[0]),
            some([Some("1"), Some("2"), Some("3")])
        );
        assert_eq!(
            column(&page.chunks[1]),
            some([Some("hello"), None, Some("")])
        );
        assert_eq!(
            column(&page.chunks[2])[..2],
            some([Some(r#"{"a":1}"#), None, None])[..2]
        );
        assert_eq!(page.truncated_cells, 1);
        assert!(page.chunks[2].is_truncated(2) && !page.chunks[2].is_truncated(0));
        assert_eq!(
            page.position,
            PagePosition {
                offset: None,
                page_size: 100,
                has_more: true,
                next_token: Some("next".into()),
                prev_token: Some("prev".into()),
                strategy: Strategy::Keyset,
                truncated: false,
            }
        );
        assert_eq!(page.fetched_at, 1_700_000_000_000.0);
    }

    #[test]
    fn offset_page_from_the_cache_has_no_tokens() {
        let (Page::Tabular(page), source) = golden("tabular-offset-cache") else {
            panic!("not tabular")
        };
        assert_eq!(source, DataSource::Cache);
        assert_eq!(page.position.offset, Some(0));
        assert_eq!(page.position.strategy, Strategy::Offset);
        assert_eq!(
            (page.position.next_token, page.position.prev_token),
            (None, None)
        );
    }

    #[test]
    fn every_other_page_kind_decodes() {
        for (name, kind) in [
            ("document-cursor", "document"),
            ("keyvalue-hash-ttl", "keyvalue"),
            ("keyvalue-object-zero", "keyvalue"),
            ("keyvalue-string-nottl", "keyvalue"),
            ("stream-novisibility", "stream"),
            ("stream-visibility-null-row", "stream"),
        ] {
            assert_eq!(golden(name).0.kind(), kind, "{name}");
        }
    }

    #[test]
    fn a_frame_without_the_identifier_is_refused() {
        assert!(decode(b"not a frame at all").is_err());
    }
}
