//! The graph stream's frames. In: `open`, `credit`, `cancel` as JSON. Out: a chunk is `0x00`, the
//! header's length in 4 bytes big endian, the JSON header and the packed rows; an end is JSON
//! alone.

use kira_service::ServiceError;
use kira_wire::Json;
use kira_wire::graphplane::{InFrame, OutHeader, WireError};

const BLOB: u8 = 0;
const FIELDS: [&str; 6] = ["t", "id", "windowKey", "params", "credit", "n"];

/// A frame that was not read, and the stream it named if that much was.
#[derive(Debug)]
pub(super) struct Refused {
    pub(super) id: Option<i64>,
    pub(super) why: String,
}

/// A field the wire does not have is a mistake of the app, not something to pass over.
pub(crate) fn known_fields(value: &Json, allowed: &[&str]) -> Result<(), String> {
    let Some(fields) = value.as_object() else {
        return Err("not an object".to_owned());
    };
    match fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(unknown) => Err(format!("unknown field \"{unknown}\"")),
        None => Ok(()),
    }
}

pub(super) fn read(message: &[u8]) -> Result<InFrame, Refused> {
    let value: Json = serde_json::from_slice(message).map_err(|error| Refused {
        id: None,
        why: error.to_string(),
    })?;
    let id = value.get("id").and_then(Json::as_i64);
    let refused = |why| Refused { id, why };
    known_fields(&value, &FIELDS).map_err(refused)?;
    serde_json::from_value(value).map_err(|error| refused(error.to_string()))
}

pub(super) fn chunk(id: i64, chunk: Json, blob: &[u8]) -> Result<Vec<u8>, ServiceError> {
    let header = serde_json::to_vec(&OutHeader {
        t: "chunk".to_owned(),
        id,
        chunk,
        error: None,
    })?;
    let length = u32::try_from(header.len())?;
    let mut frame = Vec::with_capacity(5 + header.len() + blob.len());
    frame.push(BLOB);
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(&header);
    frame.extend_from_slice(blob);
    Ok(frame)
}

pub(super) fn end(id: i64, error: Option<ServiceError>) -> Vec<u8> {
    let header = OutHeader {
        t: "end".to_owned(),
        id,
        chunk: Json::Null,
        error: error.map(|error| WireError {
            code: error.code,
            message: error.message,
        }),
    };
    // Numbers and strings only: it always encodes.
    serde_json::to_vec(&header).unwrap_or_default()
}
