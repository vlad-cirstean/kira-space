//! Frame: uvarint(length), lane byte, uvarint(id), payload. Matches Go's `internal/sidecar`.

use std::io::Read;

use kira_base::uvarint::{self, PrefixError};

/// The frame protocol version each side sends in its hello.
pub const PROTOCOL: u32 = 1;
/// The largest payload of one frame.
pub const MAX_CHUNK: usize = 64 << 10;

/// Lane, id and payload.
const MAX_BODY: u64 = (1 + uvarint::MAX_LEN + MAX_CHUNK) as u64;
const MORE: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    Control,
    Event,
    Host,
    Engine,
    GitGraph,
}

impl Lane {
    fn from_byte(byte: u8) -> Option<Self> {
        [
            Self::Control,
            Self::Event,
            Self::Host,
            Self::Engine,
            Self::GitGraph,
        ]
        .get(usize::from(byte))
        .copied()
    }
}

/// One chunk of the message `(lane, id)`. `more` marks all chunks but the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub lane: Lane,
    pub more: bool,
    pub id: u64,
    pub payload: Vec<u8>,
}

/// Why a frame could not be read or written: what can go wrong with its length prefix, and with
/// the lane and id behind it.
pub type FrameError = PrefixError;

impl Frame {
    /// Appends the wire bytes to `to`.
    pub fn encode(&self, to: &mut Vec<u8>) -> Result<(), FrameError> {
        if self.payload.len() > MAX_CHUNK {
            return Err(FrameError::TooLarge);
        }
        let mut head = vec![self.lane as u8 | if self.more { MORE } else { 0 }];
        uvarint::push(self.id, &mut head);
        uvarint::push((head.len() + self.payload.len()) as u64, to);
        to.extend_from_slice(&head);
        to.extend_from_slice(&self.payload);
        Ok(())
    }

    /// Reads one frame without reading past it; `None` on a clean end of input. Pass a buffered
    /// reader: the length is read byte by byte.
    pub fn read(from: &mut impl Read) -> Result<Option<Self>, FrameError> {
        let Some(body) = uvarint::read_body(from, MAX_BODY)? else {
            return Ok(None);
        };
        let mut rest = body.as_slice();
        let mut lane = [0];
        rest.read_exact(&mut lane)?;
        let [lane] = lane;
        let id = match uvarint::read(&mut rest) {
            Ok(Some(id)) => id,
            _ => return Err(FrameError::Malformed("bad frame id")),
        };
        let Some(kind) = Lane::from_byte(lane & !MORE) else {
            return Err(FrameError::Malformed("unknown lane"));
        };
        if rest.len() > MAX_CHUNK {
            return Err(FrameError::TooLarge);
        }
        Ok(Some(Self {
            lane: kind,
            more: lane & MORE != 0,
            id,
            payload: rest.to_vec(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::message::{Control, Event};

    /// Shared with the Go codec.
    const VECTORS: &str = include_str!("../../../../../internal/sidecar/testdata/frames.json");

    fn vectors() -> Value {
        serde_json::from_str(VECTORS).unwrap()
    }

    fn unhex(value: &Value) -> Vec<u8> {
        let text = value.as_str().unwrap();
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn frames_match_the_vectors() {
        let vectors = vectors();
        assert_eq!(vectors["protocol"], PROTOCOL);
        assert_eq!(vectors["maxChunk"], MAX_CHUNK);
        for case in vectors["frames"].as_array().unwrap() {
            let name = &case["name"];
            let wire = unhex(&case["hex"]);
            let want = Frame {
                lane: Lane::from_byte(case["lane"].as_u64().unwrap() as u8).unwrap(),
                more: case["more"].as_bool().unwrap(),
                id: case["id"].as_u64().unwrap(),
                payload: match case["text"].as_str() {
                    Some(text) => text.as_bytes().to_vec(),
                    None => unhex(&case["payloadHex"]),
                },
            };
            let got = Frame::read(&mut wire.as_slice()).unwrap().unwrap();
            assert_eq!(got, want, "{name}");
            let mut again = Vec::new();
            want.encode(&mut again).unwrap();
            assert_eq!(again, wire, "{name}");
            match want.lane {
                Lane::Control | Lane::Host => {
                    serde_json::from_slice::<Control>(&want.payload).unwrap();
                }
                Lane::Event => {
                    serde_json::from_slice::<Event>(&want.payload).unwrap();
                }
                Lane::Engine | Lane::GitGraph => {}
            }
        }
    }

    #[test]
    fn chunks_of_two_messages_interleave() {
        let vectors = vectors();
        let stream: Vec<u8> = vectors["chunked"]["frames"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(unhex)
            .collect();
        let mut from = stream.as_slice();
        let mut partial = std::collections::HashMap::<(Lane, u64), Vec<u8>>::new();
        let mut done = Vec::new();
        while let Some(frame) = Frame::read(&mut from).unwrap() {
            let key = (frame.lane, frame.id);
            partial.entry(key).or_default().extend(frame.payload);
            if !frame.more {
                done.push((key, partial.remove(&key).unwrap()));
            }
        }
        let want = vectors["chunked"]["messages"].as_array().unwrap();
        assert_eq!(done.len(), want.len());
        for (((lane, id), payload), message) in done.into_iter().zip(want) {
            assert_eq!(lane as u64, message["lane"].as_u64().unwrap());
            assert_eq!(id, message["id"].as_u64().unwrap());
            assert_eq!(payload, unhex(&message["payloadHex"]));
        }
    }

    #[test]
    fn bad_frames_are_refused() {
        for case in vectors()["bad"].as_array().unwrap() {
            let mut input = unhex(&case["hex"]);
            input.resize(
                input.len() + case["zeros"].as_u64().unwrap_or(0) as usize,
                0,
            );
            let got = match Frame::read(&mut input.as_slice()) {
                Ok(None) => "eof",
                Err(FrameError::Truncated) => "truncated",
                Err(FrameError::Malformed(_)) => "malformed",
                Err(FrameError::TooLarge) => "too-large",
                Ok(Some(_)) | Err(FrameError::Io(_)) => "other",
            };
            assert_eq!(got, case["error"].as_str().unwrap(), "{}", case["name"]);
        }
    }
}
