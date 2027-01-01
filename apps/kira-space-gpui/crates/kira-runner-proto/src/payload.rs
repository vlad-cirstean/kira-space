//! Record payloads. The journal holds them as bytes; the daemon encodes and the client decodes.
//! Output payloads are raw PTY bytes and need no wrapper. `at` is Unix milliseconds for display
//! only, never for order.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::codec;
use crate::frame::{MAX_FRAME, ProtoError};
use crate::wire::{is_zero, nil_bytes, shown};

/// The longest line chunk in one record.
pub const MAX_LINE: usize = 64 << 10;
/// Bounds a hook body so its `Record` frame fits [`MAX_FRAME`].
pub const MAX_HOOK_BODY: usize = MAX_FRAME - (4 << 10);

/// One stdout or stderr line of a pipe session. A line over [`MAX_LINE`] bytes is split into
/// chunks, all but the last with `partial` set.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinePayload {
    #[serde(rename = "s")]
    pub stream: u8,
    #[serde(rename = "p", skip_serializing_if = "is_zero")]
    pub partial: bool,
    #[serde(rename = "x", with = "nil_bytes")]
    pub text: Vec<u8>,
    pub at: i64,
}

shown!(LinePayload { stream, partial, at } len { text });

/// One hook event: the raw body and the terminal it came from.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookPayload {
    #[serde(rename = "term")]
    pub terminal: String,
    #[serde(with = "nil_bytes")]
    pub body: Vec<u8>,
    pub at: i64,
}

shown!(HookPayload { terminal, at } len { body });

/// Ends a session. `code` is the exit status, -1 when a signal ended the child. `lost` means the
/// runner restarted and the child's fate is unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExitPayload {
    pub code: i64,
    #[serde(rename = "sig", skip_serializing_if = "is_zero")]
    pub signal: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub lost: bool,
    pub at: i64,
}

/// A spawn (with the spec digest) or a PTY resize.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetaPayload {
    pub op: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub cols: u16,
    #[serde(skip_serializing_if = "is_zero")]
    pub rows: u16,
    #[serde(skip_serializing_if = "is_zero")]
    pub mode: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub digest: String,
    pub at: i64,
}

/// Encodes a payload.
pub fn encode<T: Serialize>(payload: &T) -> Result<Vec<u8>, ProtoError> {
    codec::encode(payload)
}

/// Decodes a payload within the protocol's limits.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ProtoError> {
    codec::check(bytes)?;
    codec::typed(bytes)
}
