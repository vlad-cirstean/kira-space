//! The send queues of either end. One writer thread takes frames from them: small control and host
//! messages and every event first in first out, then one chunk at a time from each bulk queue in
//! turn.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Condvar, Mutex, PoisonError};

use crate::backend::StreamError;
use crate::frame::{Frame, Lane, MAX_CHUNK};

/// A stream's `send` blocks while this much of it is queued.
const STREAM_QUEUE_LIMIT: usize = 4 << 20;

/// Whose bulk queue a message belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// Calls and close requests, by the id this side gave them.
    Call(u64),
    Stream(u64),
    /// Answers to host calls, whose ids the backend gave.
    Host(u64),
}

struct Message {
    lane: Lane,
    id: u64,
    payload: Vec<u8>,
    sent: usize,
}

impl Message {
    fn new(lane: Lane, id: u64, payload: Vec<u8>) -> Self {
        Self {
            lane,
            id,
            payload,
            sent: 0,
        }
    }

    fn next_frame(&mut self) -> Frame {
        let end = self.payload.len().min(self.sent + MAX_CHUNK);
        let frame = Frame {
            lane: self.lane,
            more: end < self.payload.len(),
            id: self.id,
            payload: self.payload[self.sent..end].to_vec(),
        };
        self.sent = end;
        frame
    }
}

struct Bulk {
    key: Key,
    messages: VecDeque<Message>,
}

impl Bulk {
    fn queued(&self) -> usize {
        self.messages
            .iter()
            .map(|message| message.payload.len() - message.sent)
            .sum()
    }
}

#[derive(Default)]
struct Queues {
    priority: VecDeque<Message>,
    bulk: VecDeque<Bulk>,
    closed: bool,
}

impl Queues {
    fn bulk(&mut self, key: Key) -> Option<&mut Bulk> {
        self.bulk.iter_mut().find(|bulk| bulk.key == key)
    }

    fn push_bulk(&mut self, key: Key, message: Message) {
        match self.bulk(key) {
            Some(bulk) => bulk.messages.push_back(message),
            None => self.bulk.push_back(Bulk {
                key,
                messages: VecDeque::from([message]),
            }),
        }
    }

    /// Behind what the key still has in bulk, else in the priority queue.
    fn push_after(&mut self, key: Key, message: Message) {
        match self.bulk(key) {
            Some(bulk) => bulk.messages.push_back(message),
            None => self.priority.push_back(message),
        }
    }

    fn take(&mut self) -> Option<Frame> {
        if let Some(mut message) = self.priority.pop_front() {
            let frame = message.next_frame();
            if frame.more {
                self.priority.push_front(message);
            }
            return Some(frame);
        }
        let mut bulk = self.bulk.pop_front()?;
        let message = bulk.messages.front_mut()?;
        let frame = message.next_frame();
        if !frame.more {
            bulk.messages.pop_front();
        }
        if !bulk.messages.is_empty() {
            self.bulk.push_back(bulk);
        }
        Some(frame)
    }
}

#[derive(Default)]
pub(crate) struct Outbound {
    queues: Mutex<Queues>,
    ready: Condvar,
    room: Condvar,
}

impl Outbound {
    fn push(&self, add: impl FnOnce(&mut Queues)) {
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        if !queues.closed {
            add(&mut queues);
            self.ready.notify_one();
        }
    }

    /// A control or host message; a large one goes to a bulk queue so it delays nothing.
    pub(crate) fn json(&self, key: Key, lane: Lane, id: u64, payload: Vec<u8>) {
        let message = Message::new(lane, id, payload);
        self.push(|queues| {
            if message.payload.len() > MAX_CHUNK {
                queues.push_bulk(key, message);
            } else {
                queues.priority.push_back(message);
            }
        });
    }

    /// An event keeps its place however large it is, so a result queued after it arrives after it.
    pub(crate) fn event(&self, id: u64, payload: Vec<u8>) {
        let message = Message::new(Lane::Event, id, payload);
        self.push(|queues| queues.priority.push_back(message));
    }

    pub(crate) fn stream(&self, lane: Lane, id: u64, payload: Vec<u8>) -> Result<(), StreamError> {
        let key = Key::Stream(id);
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        while !queues.closed
            && queues
                .bulk(key)
                .is_some_and(|bulk| bulk.queued() >= STREAM_QUEUE_LIMIT)
        {
            queues = self
                .room
                .wait(queues)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if queues.closed {
            return Err(StreamError::Closed);
        }
        queues.push_bulk(key, Message::new(lane, id, payload));
        self.ready.notify_one();
        Ok(())
    }

    /// The close of a stream follows the data it still has queued.
    pub(crate) fn close_stream(&self, id: u64, payload: Vec<u8>) {
        let message = Message::new(Lane::Control, id, payload);
        self.push(|queues| queues.push_after(Key::Stream(id), message));
    }

    /// Cancels call `id` of `key` on `lane`. A call of which nothing was sent is dropped, and no
    /// cancel goes out.
    pub(crate) fn cancel(&self, key: Key, lane: Lane, id: u64, payload: Vec<u8>) {
        self.push(|queues| {
            let unsent = queues
                .bulk(key)
                .and_then(|bulk| bulk.messages.front())
                .is_some_and(|message| message.sent == 0);
            if unsent {
                queues.bulk.retain(|bulk| bulk.key != key);
            } else {
                queues.push_after(key, Message::new(lane, id, payload));
            }
        });
    }

    /// The next frame to write; blocks for one. `None` once closed and the priority queue is empty.
    pub(crate) fn next(&self) -> Option<Frame> {
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(frame) = queues.take() {
                self.room.notify_all();
                return Some(frame);
            }
            if queues.closed {
                return None;
            }
            queues = self
                .ready
                .wait(queues)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The writer's loop: every frame onto `to`, until closed and drained.
    pub(crate) fn write_to(&self, mut to: impl Write) -> Result<(), String> {
        let mut bytes = Vec::new();
        while let Some(frame) = self.next() {
            bytes.clear();
            frame
                .encode(&mut bytes)
                .map_err(|error| error.to_string())?;
            to.write_all(&bytes)
                .and_then(|()| to.flush())
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Refuses new messages; what is queued still goes out.
    pub(crate) fn finish(&self) {
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        queues.closed = true;
        self.ready.notify_all();
        self.room.notify_all();
    }

    /// Refuses new messages and drops the bulk ones.
    pub(crate) fn close(&self) {
        let mut queues = self.queues.lock().unwrap_or_else(PoisonError::into_inner);
        queues.closed = true;
        queues.bulk.clear();
        self.ready.notify_all();
        self.room.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    fn drain(outbound: &Outbound) -> Vec<(Lane, u64, bool)> {
        outbound.push(|queues| queues.closed = false);
        let mut got = Vec::new();
        while let Some(frame) = outbound.queues.lock().unwrap().take() {
            got.push((frame.lane, frame.id, frame.more));
        }
        got
    }

    #[test]
    fn small_messages_pass_bulk_and_bulk_queues_take_turns() {
        let outbound = Outbound::default();
        outbound.json(Key::Call(1), Lane::Control, 1, vec![0; MAX_CHUNK + 1]);
        outbound
            .stream(Lane::Engine, 2, vec![0; MAX_CHUNK + 1])
            .unwrap();
        outbound.close_stream(2, b"c".to_vec());
        outbound.json(Key::Call(3), Lane::Control, 3, b"s".to_vec());
        assert_eq!(
            drain(&outbound),
            [
                (Lane::Control, 3, false),
                (Lane::Control, 1, true),
                (Lane::Engine, 2, true),
                (Lane::Control, 1, false),
                (Lane::Engine, 2, false),
                (Lane::Control, 2, false),
            ]
        );
    }

    #[test]
    fn cancel_drops_an_unsent_call_and_follows_a_started_one() {
        let outbound = Outbound::default();
        outbound.json(Key::Call(1), Lane::Control, 1, vec![0; MAX_CHUNK + 1]);
        outbound.cancel(Key::Call(1), Lane::Control, 1, b"x".to_vec());
        assert_eq!(drain(&outbound), []);

        outbound.json(Key::Call(2), Lane::Control, 2, vec![0; MAX_CHUNK + 1]);
        assert!(outbound.next().unwrap().more);
        outbound.cancel(Key::Call(2), Lane::Control, 2, b"x".to_vec());
        assert_eq!(
            drain(&outbound),
            [(Lane::Control, 2, false), (Lane::Control, 2, false)]
        );
    }

    #[test]
    fn a_full_stream_queue_blocks_until_it_drains() {
        let outbound = Arc::new(Outbound::default());
        outbound
            .stream(Lane::Engine, 1, vec![0; STREAM_QUEUE_LIMIT])
            .unwrap();
        let (done, sent) = mpsc::channel();
        let sender = outbound.clone();
        std::thread::spawn(move || {
            done.send(sender.stream(Lane::Engine, 1, vec![1])).unwrap();
        });
        assert!(sent.recv_timeout(Duration::from_millis(100)).is_err());
        assert!(outbound.next().is_some());
        sent.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    }
}
