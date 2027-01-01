//! The one place that names the CBOR library. Bytes are checked against the Go runner's decode
//! limits before anything typed runs on them.

use cbor2::{TagPolicy, ValidateOptions};
use serde::{Serialize, de::DeserializeOwned};

use crate::frame::ProtoError;

/// Where this differs from Go, only unknown keys are concerned. Looser: an empty array or map
/// nested one level deeper than 16 passes, and so does a map of 257 to 4096 pairs. Stricter: text
/// that is not UTF-8 is refused there too.
const LIMITS: ValidateOptions = ValidateOptions::well_formed()
    .with_indefinite(false)
    .with_unique_map_keys(true)
    .with_max_depth(16)
    .with_max_container_len(4096)
    .with_tags(TagPolicy::Forbid);

pub(crate) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, ProtoError> {
    cbor2::to_vec(value).map_err(|error| ProtoError::Malformed(error.to_string()))
}

/// Refuses what is not one item within the limits.
pub(crate) fn check(body: &[u8]) -> Result<(), ProtoError> {
    cbor2::validate_slice_with(body, &LIMITS)
        .map_err(|error| ProtoError::Malformed(error.to_string()))
}

/// Decodes bytes that passed [`check`].
pub(crate) fn typed<T: DeserializeOwned>(body: &[u8]) -> Result<T, ProtoError> {
    cbor2::from_slice(body).map_err(|error| ProtoError::Malformed(error.to_string()))
}
