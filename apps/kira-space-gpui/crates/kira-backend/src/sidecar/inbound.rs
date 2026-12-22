//! Reassembles the chunks the backend sends into whole messages.

use std::collections::HashMap;
use std::io::{BufReader, Read};

use crate::backend::{MAX_JSON_MESSAGE, MAX_STREAM_MESSAGE};
use crate::frame::{Frame, FrameError, Lane};

pub(super) struct Inbound<R> {
    from: BufReader<R>,
    partial: HashMap<(Lane, u64), Vec<u8>>,
}

impl<R: Read> Inbound<R> {
    pub(super) fn new(from: R) -> Self {
        Self {
            from: BufReader::with_capacity(128 << 10, from),
            partial: HashMap::new(),
        }
    }

    /// The next whole message; `None` at a clean end of input.
    pub(super) fn next(&mut self) -> Result<Option<(Lane, u64, Vec<u8>)>, FrameError> {
        while let Some(frame) = Frame::read(&mut self.from)? {
            let limit = match frame.lane {
                Lane::Engine | Lane::GitGraph => MAX_STREAM_MESSAGE,
                Lane::Control | Lane::Event | Lane::Host => MAX_JSON_MESSAGE,
            };
            let key = (frame.lane, frame.id);
            let mut payload = self.partial.remove(&key).unwrap_or_default();
            if payload.len() + frame.payload.len() > limit {
                return Err(FrameError::TooLarge);
            }
            if payload.is_empty() {
                payload = frame.payload;
            } else {
                payload.extend_from_slice(&frame.payload);
            }
            if !frame.more {
                return Ok(Some((frame.lane, frame.id, payload)));
            }
            self.partial.insert(key, payload);
        }
        Ok(None)
    }
}
