//! The `gitgraph` stream: a walk of the commit graph, page by page, two pages ahead. A page comes
//! as a blob frame: a zero byte, the header's length, the JSON header and the FlatBuffers page.

use kira_backend::message::StreamName;
use kira_core::streams::{Inbound, StreamProtocol};
use kira_wire::gitrpc::{GraphChunk, GraphStreamParams};
use kira_wire::gitwire_generated::gitwire;
use kira_wire::graphplane::{OutHeader, WireError};
use serde_json::json;

use crate::store::{DecorationRef, PackedChunk};

const INITIAL_CREDIT: u32 = 2;

pub struct GraphPage {
    pub chunk: GraphChunk,
    /// The rows; `None` for a page that carries none.
    pub rows: Option<PackedChunk>,
}

pub enum GraphMessage {
    Page(Box<GraphPage>),
    End(Option<WireError>),
    /// The page cannot be read: drop the request, which cancels the walk.
    Unreadable(String),
}

pub struct GraphPlane;

/// Opens walk `id`.
pub fn open_message(id: u64, window_key: &str, params: &GraphStreamParams) -> Vec<u8> {
    bytes(&json!({
        "t": "open",
        "id": id,
        "windowKey": window_key,
        "params": params,
        "credit": INITIAL_CREDIT,
    }))
}

/// Allows the backend one more page of walk `id`; send it once a page is applied.
pub fn credit_message(id: u64) -> Vec<u8> {
    bytes(&json!({ "t": "credit", "id": id, "n": 1 }))
}

fn bytes(value: &serde_json::Value) -> Vec<u8> {
    value.to_string().into_bytes()
}

/// The JSON header and the blob behind it; a plain text frame has no blob.
fn split(message: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let Some((&0, rest)) = message.split_first() else {
        return Some((message, None));
    };
    let (length, rest) = rest.split_first_chunk::<4>()?;
    let (header, blob) = rest.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    Some((header, Some(blob)))
}

fn words(column: &[u8]) -> Option<Vec<u32>> {
    let (words, rest) = column.as_chunks::<4>();
    rest.is_empty()
        .then(|| words.iter().map(|w| u32::from_le_bytes(*w)).collect())
}

pub(crate) fn decoration(kind: &str, name: Option<&str>, is_head: bool) -> Option<DecorationRef> {
    Some(match kind {
        "branch" => DecorationRef::Branch {
            name: name?.to_owned(),
            is_head,
        },
        "remoteBranch" => DecorationRef::RemoteBranch {
            name: name?.to_owned(),
        },
        "tag" => DecorationRef::Tag {
            name: name?.to_owned(),
        },
        "head" => DecorationRef::Head,
        "stash" => DecorationRef::Stash {
            index: name?.parse().ok()?,
        },
        _ => return None,
    })
}

fn packed(blob: &[u8]) -> Option<PackedChunk> {
    if blob.len() < 8 || !gitwire::frame_buffer_has_identifier(blob) {
        return None;
    }
    let table = gitwire::root_as_frame(blob)
        .ok()?
        .payload_as_packed_commit_chunk()?;
    let mut decorations = Vec::new();
    for row in table.decorations() {
        let refs = row
            .refs()
            .iter()
            .map(|r| decoration(r.kind(), r.name(), r.is_head()))
            .collect::<Option<Vec<_>>>()?;
        decorations.push((row.row(), refs));
    }
    Some(PackedChunk {
        from: table.from(),
        to: table.to(),
        sha_width: usize::from(table.sha_width_bytes()),
        shas: table.shas().bytes().to_vec(),
        parent_offsets: words(table.parent_offsets().bytes())?,
        parent_shas: table.parent_shas().bytes().to_vec(),
        identity_ids: words(table.identity_ids().bytes())?,
        times: words(table.times().bytes())?,
        subject_bytes: table.subject_bytes().bytes().to_vec(),
        subject_offsets: words(table.subject_offsets().bytes())?,
        dictionary_base: table.dictionary_base(),
        dictionary: table.dictionary().iter().map(str::to_owned).collect(),
        decorations,
    })
}

fn page(mut chunk: GraphChunk, blob: Option<&[u8]>) -> GraphMessage {
    let commits = std::mem::take(&mut chunk.commits);
    let rows = match blob {
        None if commits.is_null() => None,
        Some(blob) if commits["$fb"] == "gitwire/1" && commits["d"]["$blob"] == true => {
            match packed(blob) {
                Some(rows) => Some(rows),
                None => return GraphMessage::Unreadable("the page is not a commit chunk".into()),
            }
        }
        _ => return GraphMessage::Unreadable("the page's rows are missing".into()),
    };
    GraphMessage::Page(Box::new(GraphPage { chunk, rows }))
}

impl StreamProtocol for GraphPlane {
    type Item = GraphMessage;
    const NAME: StreamName = StreamName::GitGraph;

    fn decode(message: Vec<u8>) -> Inbound<GraphMessage> {
        let Some((header, blob)) = split(&message) else {
            return Inbound::Broken;
        };
        let Ok(header) = serde_json::from_slice::<OutHeader>(header) else {
            return Inbound::Broken;
        };
        let Ok(id) = u64::try_from(header.id) else {
            return Inbound::Broken;
        };
        match header.t.as_str() {
            "end" => Inbound::Reply {
                id,
                item: GraphMessage::End(header.error),
                last: true,
            },
            "chunk" => {
                let item = match kira_wire::decode::<GraphChunk>(header.chunk) {
                    Ok(chunk) => page(chunk, blob),
                    Err(error) => GraphMessage::Unreadable(error.to_string()),
                };
                Inbound::Reply {
                    id,
                    item,
                    last: false,
                }
            }
            _ => Inbound::Ignored,
        }
    }

    fn cancel(id: u64) -> Option<Vec<u8>> {
        Some(bytes(&json!({ "t": "cancel", "id": id })))
    }
}
