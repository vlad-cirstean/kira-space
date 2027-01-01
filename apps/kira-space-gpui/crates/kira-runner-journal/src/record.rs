//! One record on disk: `uvarint bodyLen | body | crc32c` (little endian) over the length prefix
//! and the body. `body = u8 kind | uvarint seq | payload`.

use std::fmt;
use std::io::{self, Read};

use kira_base::uvarint::{self, PrefixError};

use crate::Error;

/// Bounds one record payload; it equals the protocol's largest frame.
pub const MAX_PAYLOAD: usize = 1 << 20;

const CRC_LEN: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// PTY bytes.
    Output = 1,
    /// A stdout or stderr line of a pipe session.
    Line,
    /// A raw hook body and its terminal id.
    Hook,
    /// Exit code and signal.
    Exit,
    /// A lost range and its reason; the payload is [`encode_gap`]'s.
    Gap,
    /// A resize, or the digest of the spawn arguments.
    Meta,
}

impl Kind {
    fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Output,
            2 => Self::Line,
            3 => Self::Hook,
            4 => Self::Exit,
            5 => Self::Gap,
            6 => Self::Meta,
            _ => return None,
        })
    }

    /// Whether a record of this kind is on disk before the append returns.
    pub(crate) fn durable(self) -> bool {
        matches!(self, Self::Hook | Self::Exit)
    }
}

/// One journal entry. The payload is opaque to the journal except for [`Kind::Gap`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    pub seq: u64,
    pub payload: Vec<u8>,
}

pub(crate) fn append(to: &mut Vec<u8>, kind: Kind, seq: u64, payload: &[u8]) {
    let start = to.len();
    uvarint::push((1 + uvarint::len(seq) + payload.len()) as u64, to);
    to.push(kind as u8);
    uvarint::push(seq, to);
    to.extend_from_slice(payload);
    let sum = crc32c::crc32c(&to[start..]);
    to.extend_from_slice(&sum.to_le_bytes());
}

#[derive(Debug)]
pub(crate) enum Decoded {
    /// A clean end of the data.
    End,
    /// The record is cut short by the end of the data.
    Torn,
    /// The record is complete but fails its checks. The size is 0 when a garbled length leaves
    /// the extent unknown.
    Bad(u64),
    /// The record and the bytes it takes.
    Record(Record, u64),
}

/// Reads one record. `remaining` is the number of bytes left in the file.
pub(crate) fn decode(from: &mut impl Read, remaining: u64) -> io::Result<Decoded> {
    let length = match uvarint::read(from) {
        Ok(Some(length)) => length,
        Ok(None) if remaining == 0 => return Ok(Decoded::End),
        Ok(None) | Err(PrefixError::Truncated) => return Ok(Decoded::Torn),
        Err(PrefixError::Io(error)) => return Err(error),
        Err(PrefixError::Malformed(_) | PrefixError::TooLarge) => return Ok(Decoded::Bad(0)),
    };
    let mut head = Vec::with_capacity(uvarint::MAX_LEN);
    uvarint::push(length, &mut head);
    let prefix = head.len() as u64;
    if length > remaining || prefix + length + CRC_LEN > remaining {
        return Ok(Decoded::Torn);
    }
    if !(2..=(MAX_PAYLOAD + 1 + uvarint::MAX_LEN) as u64).contains(&length) {
        return Ok(Decoded::Bad(0));
    }
    let size = prefix + length + CRC_LEN;
    let mut body = vec![0; (length + CRC_LEN) as usize];
    if let Err(error) = from.read_exact(&mut body) {
        return match error.kind() {
            io::ErrorKind::UnexpectedEof => Ok(Decoded::Torn),
            _ => Err(error),
        };
    }
    let Some((checked, sum)) = body.split_last_chunk::<4>() else {
        return Ok(Decoded::Bad(size));
    };
    if crc32c::crc32c_append(crc32c::crc32c(&head), checked) != u32::from_le_bytes(*sum) {
        return Ok(Decoded::Bad(size));
    }
    let kind = checked.first().copied().and_then(Kind::from_byte);
    let number = checked
        .get(1..)
        .and_then(|rest| uvarint::decode(rest).ok()?);
    let (Some(kind), Some((seq @ 1.., used))) = (kind, number) else {
        return Ok(Decoded::Bad(size));
    };
    // The payload keeps the buffer it was read into.
    body.truncate(length as usize);
    body.drain(..1 + used);
    let record = Record {
        kind,
        seq,
        payload: body,
    };
    Ok(Decoded::Record(record, size))
}

/// Why a range of records is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapReason {
    /// Output trimmed by retention.
    Retention = 1,
    /// Output lost while the disk was full.
    Disk,
    /// Records dropped by recovery.
    Corrupt,
}

impl fmt::Display for GapReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Retention => "retention",
            Self::Disk => "disk",
            Self::Corrupt => "corrupt",
        })
    }
}

/// The payload of a [`Kind::Gap`] record. `from` and `to` are the lost range, both 0 when
/// unknown; `bytes` is the lost output size when known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    pub reason: GapReason,
    pub from: u64,
    pub to: u64,
    pub bytes: u64,
}

pub fn encode_gap(gap: Gap) -> Vec<u8> {
    let mut payload = vec![gap.reason as u8];
    for value in [gap.from, gap.to, gap.bytes] {
        uvarint::push(value, &mut payload);
    }
    payload
}

pub fn decode_gap(payload: &[u8]) -> Result<Gap, Error> {
    let (&reason, mut rest) = payload.split_first().ok_or(Error::BadRecord)?;
    let reason = match reason {
        1 => GapReason::Retention,
        2 => GapReason::Disk,
        3 => GapReason::Corrupt,
        _ => return Err(Error::BadRecord),
    };
    let mut values = [0; 3];
    for value in &mut values {
        let Ok(Some((read, used))) = uvarint::decode(rest) else {
            return Err(Error::BadRecord);
        };
        *value = read;
        rest = &rest[used..];
    }
    let [from, to, bytes] = values;
    Ok(Gap {
        reason,
        from,
        to,
        bytes,
    })
}
