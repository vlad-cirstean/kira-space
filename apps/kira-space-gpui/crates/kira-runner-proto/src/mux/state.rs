//! Everything the session tasks and the streams share, behind one lock.

use kira_base::sync::unpoisoned;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Mutex, MutexGuard};
use std::task::Waker;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use kira_base::clock::deadline;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

use super::session::Config;

/// Window a peer is assumed to have until its first update.
pub(crate) const INITIAL_PEER_WINDOW: u32 = 256 << 10;
/// Frames a stream may hold in the send queue before its writer waits.
pub(crate) const QUEUED_FRAMES: usize = 2;
/// Streams the peer may open before we accept them.
pub(crate) const ACCEPT_BACKLOG: usize = 1024;
/// Received chunks shorter than this are merged, so tiny frames cost no allocation each.
const MERGE_BELOW: usize = 4 << 10;

#[derive(Default)]
pub(crate) struct Slot {
    pub(crate) received: VecDeque<BytesMut>,
    pub(crate) peer_fin: bool,
    pub(crate) read_waker: Option<Waker>,
    /// Bytes the application took, in total and since the last window update.
    pub(crate) read_total: u32,
    pub(crate) unreported: u32,

    pub(crate) syn_pending: bool,
    pub(crate) update_pending: bool,
    pub(crate) queued: VecDeque<Bytes>,
    /// Bytes handed to the send queue, and what the peer says it consumed of them.
    pub(crate) written: u32,
    pub(crate) consumed: u32,
    pub(crate) window: u32,
    pub(crate) write_closed: bool,
    pub(crate) fin_sent: bool,
    /// Frames queued or being written to the transport.
    pub(crate) unwritten: usize,
    pub(crate) write_waker: Option<Waker>,
    pub(crate) flush_waker: Option<Waker>,

    pub(crate) in_control: bool,
    pub(crate) in_ready: bool,
    pub(crate) dropped: bool,
}

impl Slot {
    pub(crate) fn new() -> Slot {
        Slot {
            window: INITIAL_PEER_WINDOW,
            ..Slot::default()
        }
    }

    /// Appends received bytes.
    pub(crate) fn push(&mut self, data: BytesMut) {
        match self.received.back_mut() {
            Some(last) if last.len() < MERGE_BELOW && data.len() < MERGE_BELOW => {
                last.extend_from_slice(&data);
            }
            _ => self.received.push_back(data),
        }
    }

    /// Dropped by the application and nothing left to send.
    pub(crate) fn finished(&self) -> bool {
        self.dropped && self.fin_sent
    }
}

pub(crate) struct State {
    pub(crate) streams: HashMap<u32, Slot>,
    /// The last id this side used. Clients use odd ids and servers even ones.
    pub(crate) last_id: u32,
    pub(crate) accept: VecDeque<u32>,
    /// Streams with a SYN or a window update to send; these go before data.
    pub(crate) control: VecDeque<u32>,
    /// Streams with data or a FIN to send, served in turn.
    pub(crate) ready: VecDeque<u32>,
    pub(crate) nop: bool,
    /// Received bytes no stream has read.
    pub(crate) buffered: usize,
    pub(crate) last_received: Instant,
    /// The receive task is waiting for the application, so silence means nothing.
    pub(crate) paused: bool,
    pub(crate) error: Option<(io::ErrorKind, &'static str)>,
    /// The transport refused a write. Reading goes on: the peer's last bytes may still wait.
    pub(crate) write_error: Option<io::ErrorKind>,
}

pub(crate) struct Shared {
    state: Mutex<State>,
    pub(crate) config: Config,
    /// Wakes the send task.
    pub(crate) sendable: Notify,
    /// Wakes the receive task when buffer or backlog room appears.
    pub(crate) room: Notify,
    pub(crate) accepted: Notify,
    pub(crate) closed: watch::Sender<bool>,
}

impl Shared {
    pub(crate) fn new(config: Config, first_id: u32) -> Shared {
        Shared {
            state: Mutex::new(State {
                streams: HashMap::new(),
                last_id: first_id,
                accept: VecDeque::new(),
                control: VecDeque::new(),
                ready: VecDeque::new(),
                nop: false,
                buffered: 0,
                last_received: deadline(Duration::ZERO),
                paused: false,
                error: None,
                write_error: None,
            }),
            config,
            sendable: Notify::new(),
            room: Notify::new(),
            accepted: Notify::new(),
            closed: watch::Sender::new(false),
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        unpoisoned(self.state.lock())
    }

    /// Refuses further writes and wakes the writers.
    pub(crate) fn fail_writes(&self, kind: io::ErrorKind) {
        let mut wakers = Vec::new();
        {
            let mut state = self.lock();
            state.write_error = Some(kind);
            for slot in state.streams.values_mut() {
                wakers.extend(slot.write_waker.take());
                wakers.extend(slot.flush_waker.take());
            }
        }
        wakers.into_iter().for_each(Waker::wake);
    }

    /// Ends the session. The first reason wins.
    pub(crate) fn fail(&self, kind: io::ErrorKind, reason: &'static str) {
        let mut wakers = Vec::new();
        {
            let mut state = self.lock();
            if state.error.is_some() {
                return;
            }
            state.error = Some((kind, reason));
            for slot in state.streams.values_mut() {
                wakers.extend(slot.read_waker.take());
                wakers.extend(slot.write_waker.take());
                wakers.extend(slot.flush_waker.take());
            }
        }
        wakers.into_iter().for_each(Waker::wake);
        self.closed.send_replace(true);
        self.accepted.notify_waiters();
    }
}

impl State {
    pub(crate) fn check(&self) -> io::Result<()> {
        match self.error {
            Some((kind, reason)) => Err(io::Error::new(kind, reason)),
            None => Ok(()),
        }
    }

    /// [`State::check`], and whether the transport still takes bytes.
    pub(crate) fn check_write(&self) -> io::Result<()> {
        self.check()?;
        match self.write_error {
            Some(kind) => Err(io::Error::new(kind, "transport failed")),
            None => Ok(()),
        }
    }

    pub(crate) fn queue_control(&mut self, id: u32) {
        if let Some(slot) = self.streams.get_mut(&id)
            && !slot.in_control
        {
            slot.in_control = true;
            self.control.push_back(id);
        }
    }

    pub(crate) fn queue_ready(&mut self, id: u32) {
        if let Some(slot) = self.streams.get_mut(&id)
            && !slot.in_ready
        {
            slot.in_ready = true;
            self.ready.push_back(id);
        }
    }

    /// Queues the FIN after the stream's data, once.
    pub(crate) fn close_write(&mut self, id: u32) {
        let Some(slot) = self.streams.get_mut(&id) else {
            return;
        };
        if !slot.write_closed {
            slot.write_closed = true;
            slot.unwritten += 1;
            let waker = slot.write_waker.take();
            self.queue_ready(id);
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }
}
