//! The uvarint length prefix of framed streams: uvarint(length), then that many bytes. Matches
//! Go's `internal/lenframe`.

use std::fmt;
use std::io::{self, Read};

/// The most bytes a value takes.
pub const MAX_LEN: usize = 10;

#[derive(Debug)]
pub enum PrefixError {
    TooLarge,
    Malformed(&'static str),
    Truncated,
    Io(io::Error),
}

impl fmt::Display for PrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("frame too large"),
            Self::Malformed(why) => write!(f, "malformed frame: {why}"),
            Self::Truncated => f.write_str("frame cut short"),
            Self::Io(error) => write!(f, "frame read: {error}"),
        }
    }
}

impl std::error::Error for PrefixError {}

impl From<io::Error> for PrefixError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::UnexpectedEof => Self::Truncated,
            _ => Self::Io(error),
        }
    }
}

/// The bytes [`push`] writes for `value`.
pub fn len(value: u64) -> usize {
    (64 - (value | 1).leading_zeros()).div_ceil(7) as usize
}

pub fn push(mut value: u64, to: &mut Vec<u8>) {
    while value >= 0x80 {
        to.push(value as u8 | 0x80);
        value >>= 7;
    }
    to.push(value as u8);
}

/// Adds the byte at `index` to `value`; true on the last byte.
fn add(value: &mut u64, index: usize, byte: u8) -> Result<bool, PrefixError> {
    if index == MAX_LEN - 1 && byte > 1 {
        return Err(PrefixError::Malformed("uvarint overflow"));
    }
    *value |= u64::from(byte & 0x7f) << (7 * index);
    Ok(byte < 0x80)
}

/// The value at the head of a growing buffer and the bytes it takes; `None` until all of them are
/// there.
pub fn decode(from: &[u8]) -> Result<Option<(u64, usize)>, PrefixError> {
    let mut value = 0;
    for (index, &byte) in from.iter().take(MAX_LEN).enumerate() {
        if add(&mut value, index, byte)? {
            return Ok(Some((value, index + 1)));
        }
    }
    Ok(None)
}

/// Reads one value without reading past it; `None` when the input ends before the first byte.
pub fn read(from: &mut impl Read) -> Result<Option<u64>, PrefixError> {
    let mut value = 0;
    let mut index = 0;
    loop {
        let mut byte = [0];
        if let Err(error) = from.read_exact(&mut byte) {
            return match error.kind() {
                io::ErrorKind::UnexpectedEof if index == 0 => Ok(None),
                _ => Err(error.into()),
            };
        }
        let [byte] = byte;
        if add(&mut value, index, byte)? {
            return Ok(Some(value));
        }
        index += 1;
    }
}

/// Reads the body of the next frame, of 1 to `limit` bytes, without reading past it; `None` on a
/// clean end of input.
pub fn read_body(from: &mut impl Read, limit: u64) -> Result<Option<Vec<u8>>, PrefixError> {
    let Some(length) = read(from)? else {
        return Ok(None);
    };
    if length > limit {
        return Err(PrefixError::TooLarge);
    }
    if length == 0 {
        return Err(PrefixError::Malformed("empty frame"));
    }
    // Grows with the bytes that arrive, so a lying length header costs nothing.
    let mut body = Vec::new();
    from.take(length).read_to_end(&mut body)?;
    if (body.len() as u64) < length {
        return Err(PrefixError::Truncated);
    }
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// The frame vectors shared with the Go codec.
    const VECTORS: &str = include_str!("../../../../../internal/sidecar/testdata/frames.json");

    #[test]
    fn decode_agrees_with_read_at_every_split() {
        let vectors: Value = serde_json::from_str(VECTORS).unwrap();
        let cases = ["frames", "bad"]
            .iter()
            .flat_map(|list| vectors[list].as_array().unwrap());
        for case in cases {
            let hex = case["hex"].as_str().unwrap();
            let wire: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            let mut rest = wire.as_slice();
            let whole = read(&mut rest);
            let used = wire.len() - rest.len();
            for split in 0..=wire.len() {
                let name = format!("{} split at {split}", case["name"]);
                match (decode(&wire[..split]), &whole) {
                    (Ok(Some(got)), Ok(Some(value))) => {
                        assert!(split >= used, "{name}");
                        assert_eq!(got, (*value, used), "{name}");
                    }
                    (Ok(None), Ok(Some(_))) => assert!(split < used, "{name}"),
                    (Ok(None), Ok(None) | Err(PrefixError::Truncated)) => {}
                    (Ok(None), Err(_)) => assert!(split < used, "{name}"),
                    (Err(PrefixError::Malformed(_)), Err(PrefixError::Malformed(_))) => {}
                    (got, _) => panic!("{name}: {got:?}"),
                }
            }
        }
    }
}
