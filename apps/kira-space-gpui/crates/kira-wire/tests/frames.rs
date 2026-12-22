//! The golden `res` frames the Go encoder writes read back, field by field, to the dump Go took
//! from the pages it encoded.

use std::path::Path;

use kira_wire::wire_generated::wire::{
    Chunk, DocumentPage, KeyValuePage, Page, PageBody, PagePosition, StreamPage, TabularPage,
    root_as_frame,
};
use serde_json::{Value, json};

const FRAMES: &str = "../../../kira-space/internal/adapterhost/testdata/frames";

/// Go writes an integral float without a fraction.
#[expect(
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    reason = "exact integers only"
)]
fn number(value: f64) -> Value {
    if value == value.trunc() {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn chunk(chunk: Chunk<'_>) -> Value {
    json!({
        "data": chunk.data().iter().collect::<Vec<_>>(),
        "offsets": chunk.offsets().iter().collect::<Vec<_>>(),
        "nulls": chunk.nulls().iter().collect::<Vec<_>>(),
        "truncated": chunk.truncated().iter().collect::<Vec<_>>(),
        "binary": chunk.binary().map(|v| v.iter().collect::<Vec<_>>()).unwrap_or_default(),
    })
}

fn position(position: PagePosition<'_>) -> Value {
    json!({
        "offset": position.offset(),
        "pageSize": position.page_size(),
        "hasMore": position.has_more(),
        "nextToken": position.next_token(),
        "prevToken": position.prev_token(),
        "strategy": position.strategy().variant_name(),
        "truncated": position.truncated(),
    })
}

fn tabular(page: TabularPage<'_>) -> Value {
    let columns: Vec<Value> = page
        .columns()
        .iter()
        .map(|column| {
            json!({
                "name": column.name(),
                "dataType": column.data_type(),
                "typeClass": column.type_class().variant_name(),
                "nullable": column.nullable(),
                "isPrimaryKey": column.is_primary_key(),
                "generated": column.generated(),
            })
        })
        .collect();
    json!({
        "type": "tabular",
        "columns": columns,
        "rowCount": page.row_count(),
        "chunks": page.chunks().iter().map(chunk).collect::<Vec<_>>(),
        "position": position(page.position()),
        "truncatedCells": page.truncated_cells(),
        "byteSize": number(page.byte_size()),
        "fetchedAt": number(page.fetched_at()),
    })
}

fn document(page: DocumentPage<'_>) -> Value {
    json!({
        "type": "document",
        "position": position(page.position()),
        "ids": chunk(page.ids()),
        "bodies": chunk(page.bodies()),
        "rowCount": page.row_count(),
        "byteSize": number(page.byte_size()),
        "fetchedAt": number(page.fetched_at()),
    })
}

fn key_value(page: KeyValuePage<'_>) -> Value {
    json!({
        "type": "keyvalue",
        "position": position(page.position()),
        // flatc suffixes the names that are keywords somewhere.
        "redisType": page.redis_type().variant_name().map(|name| name.trim_end_matches('_')),
        "ttlMs": page.ttl_ms().map(number),
        "memoryBytes": page.memory_bytes().map(number),
        "fields": chunk(page.fields()),
        "values": chunk(page.values()),
        "rowCount": page.row_count(),
        "byteSize": number(page.byte_size()),
        "fetchedAt": number(page.fetched_at()),
    })
}

fn stream(page: StreamPage<'_>) -> Value {
    json!({
        "type": "stream",
        "position": position(page.position()),
        "keys": chunk(page.keys()),
        "headers": chunk(page.headers()),
        "attrs": chunk(page.attrs()),
        "timestamps": chunk(page.timestamps()),
        "bodies": chunk(page.bodies()),
        "rowCount": page.row_count(),
        "byteSize": number(page.byte_size()),
        "fetchedAt": number(page.fetched_at()),
        "visibilityTimeoutSeconds": page.visibility_timeout_seconds(),
        "maxReceiveCount": page.max_receive_count(),
    })
}

fn body(page: Page<'_>) -> Value {
    match page.body_type() {
        PageBody::TabularPage => page.body_as_tabular_page().map(tabular),
        PageBody::DocumentPage => page.body_as_document_page().map(document),
        PageBody::KeyValuePage => page.body_as_key_value_page().map(key_value),
        PageBody::StreamPage => page.body_as_stream_page().map(stream),
        _ => None,
    }
    .unwrap_or_default()
}

#[test]
fn golden_frames_read_back() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(FRAMES);
    let mut read = 0;
    for entry in std::fs::read_dir(&dir).expect("frame directory") {
        let path = entry.expect("frame directory").path();
        if path.extension().is_none_or(|e| e != "bin") {
            continue;
        }
        let bytes = std::fs::read(&path).expect("frame");
        let dump = std::fs::read_to_string(path.with_extension("json")).expect("dump");
        let want: Value = serde_json::from_str(&dump).expect("dump");

        let frame = root_as_frame(&bytes).expect("a valid frame");
        assert!(frame.ok() && frame.error().is_none(), "{}", path.display());
        let response = frame.payload_as_read_response().expect("a read response");
        let got = json!({
            "id": frame.id(),
            "source": response.source().variant_name(),
            "page": body(response.page()),
        });
        assert_eq!(got, want, "{}", path.display());
        read += 1;
    }
    assert_eq!(read, 8, "golden frames");
}
