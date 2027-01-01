//! Reassembles the chunks the other side sends into whole messages.

use std::collections::HashMap;
use std::io::{BufReader, Read};

use crate::backend::lane_limit;
use crate::frame::{Frame, FrameError, Lane};

pub(crate) struct Inbound<R> {
    from: BufReader<R>,
    partial: HashMap<(Lane, u64), Vec<u8>>,
}

impl<R: Read> Inbound<R> {
    pub(crate) fn new(from: R) -> Self {
        Self {
            from: BufReader::with_capacity(128 << 10, from),
            partial: HashMap::new(),
        }
    }

    /// The next whole message; `None` at a clean end of input.
    pub(crate) fn next(&mut self) -> Result<Option<(Lane, u64, Vec<u8>)>, FrameError> {
        self.next_within(|_, _| 0)
    }

    /// [`Inbound::next`] where `allowed` may let a message pass its lane's limit; asked only for
    /// one over it.
    pub(crate) fn next_within(
        &mut self,
        allowed: impl Fn(Lane, u64) -> usize,
    ) -> Result<Option<(Lane, u64, Vec<u8>)>, FrameError> {
        while let Some(frame) = Frame::read(&mut self.from)? {
            let limit = lane_limit(frame.lane);
            let key = (frame.lane, frame.id);
            let mut payload = self.partial.remove(&key).unwrap_or_default();
            let size = payload.len() + frame.payload.len();
            if size > limit && size > allowed(frame.lane, frame.id) {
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
