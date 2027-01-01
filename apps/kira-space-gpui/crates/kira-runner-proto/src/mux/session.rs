//! The session and its driver, which receives, sends and keeps alive.

use std::collections::hash_map::Entry;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use kira_base::clock::deadline;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::{MissedTickBehavior, interval};

use super::frame::{self, Command, HEADER, Header, UPD_LEN};
use super::state::{ACCEPT_BACKLOG, Shared, Slot};
use super::stream::Stream;
use crate::Driver;
use crate::transport::ByteStream;

/// Bytes of data frames gathered into one transport write.
const BATCH: usize = 64 << 10;

/// Both ends must agree on these; the defaults are the runner's.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub keep_alive_interval: Duration,
    pub keep_alive_timeout: Duration,
    pub max_frame_size: usize,
    pub max_receive_buffer: usize,
    pub max_stream_buffer: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            keep_alive_interval: Duration::from_secs(10),
            keep_alive_timeout: Duration::from_secs(30),
            max_frame_size: 32 << 10,
            max_receive_buffer: 4 << 20,
            max_stream_buffer: 256 << 10,
        }
    }
}

/// A multiplexed link. Its [`Driver`] moves the bytes. Dropping the session ends its streams, and
/// the driver then closes the link, so run it to its end: dropping it ends the session and drops
/// the link without that.
pub struct Session {
    shared: Arc<Shared>,
}

impl Session {
    /// The client's first stream id is 3, the server's is 2.
    pub fn client<T: ByteStream>(link: T, config: Config) -> (Session, Driver) {
        Session::start(link, config, 1)
    }

    pub fn server<T: ByteStream>(link: T, config: Config) -> (Session, Driver) {
        Session::start(link, config, 0)
    }

    fn start<T: ByteStream>(link: T, config: Config, first_id: u32) -> (Session, Driver) {
        let shared = Arc::new(Shared::new(config, first_id));
        let (mut read, mut write) = tokio::io::split(link);
        let running = shared.clone();
        // A panic unwinds past `until_closed`, and a caller may drop the driver: without this
        // every stream would then wait forever.
        let guard = CloseOnDrop(shared.clone());
        let driver = Box::pin(async move {
            let _guard = guard;
            tokio::join!(
                until_closed(running.clone(), receive(running.clone(), &mut read)),
                until_closed(running.clone(), send(running.clone(), &mut write)),
                until_closed(running.clone(), keepalive(running.clone())),
            );
            // What was written reaches the peer: a process link drains before it is killed.
            Box::new(read.unsplit(write)).close().await;
        });
        (Session { shared }, driver)
    }

    pub fn open(&self) -> io::Result<Stream> {
        let mut state = self.shared.lock();
        state.check_write()?;
        let Some(id) = state.last_id.checked_add(2) else {
            return Err(io::Error::other("stream ids used up"));
        };
        state.last_id = id;
        let mut slot = Slot::new();
        slot.syn_pending = true;
        state.streams.insert(id, slot);
        state.queue_control(id);
        drop(state);
        self.shared.sendable.notify_one();
        Ok(Stream::new(self.shared.clone(), id))
    }

    /// Waits for a stream the peer opened.
    pub async fn accept(&self) -> io::Result<Stream> {
        loop {
            let notified = self.shared.accepted.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut state = self.shared.lock();
                state.check()?;
                if let Some(id) = state.accept.pop_front() {
                    drop(state);
                    self.shared.room.notify_one();
                    return Ok(Stream::new(self.shared.clone(), id));
                }
            }
            notified.await;
        }
    }

    pub fn is_closed(&self) -> bool {
        *self.shared.closed.borrow()
    }

    pub async fn closed(&self) {
        let mut closed = self.shared.closed.subscribe();
        // The sender lives as long as `self`, so the wait cannot fail.
        closed.wait_for(|closed| *closed).await.ok();
    }

    /// Received bytes no stream has read yet.
    pub fn buffered(&self) -> usize {
        self.shared.lock().buffered
    }

    pub fn close(&self) {
        self.shared
            .fail(io::ErrorKind::BrokenPipe, "session closed");
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

/// Runs one part of the driver until it ends or the session does, so a blocked transport call
/// cannot outlive it.
async fn until_closed(shared: Arc<Shared>, part: impl Future<Output = io::Result<()>>) {
    let mut closed = shared.closed.subscribe();
    tokio::select! {
        result = part => match result {
            Ok(()) => shared.fail(io::ErrorKind::BrokenPipe, "session closed"),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                shared.fail(io::ErrorKind::InvalidData, "invalid protocol");
            }
            Err(e) => shared.fail(e.kind(), "transport failed"),
        },
        _ = closed.wait_for(|closed| *closed) => {}
    }
}

struct CloseOnDrop(Arc<Shared>);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        // The first reason wins, so a part that ended normally keeps its own.
        self.0
            .fail(io::ErrorKind::BrokenPipe, "session driver ended");
    }
}

async fn receive<R: AsyncRead + Unpin>(shared: Arc<Shared>, read: R) -> io::Result<()> {
    let mut read = BufReader::with_capacity(8 << 10, read);
    loop {
        wait_for_room(&shared).await;
        let mut head = [0u8; HEADER];
        read.read_exact(&mut head).await?;
        shared.lock().last_received = deadline(Duration::ZERO);
        let header = Header::decode(head)
            .map_err(|refused| io::Error::new(io::ErrorKind::InvalidData, refused.0))?;
        let id = header.stream;
        match header.command {
            Command::Nop => {}
            Command::Syn => {
                let mut state = shared.lock();
                if let Entry::Vacant(vacant) = state.streams.entry(id) {
                    vacant.insert(Slot::new());
                    state.accept.push_back(id);
                    drop(state);
                    shared.accepted.notify_waiters();
                }
            }
            Command::Fin => {
                let waker = shared.lock().streams.get_mut(&id).and_then(|slot| {
                    slot.peer_fin = true;
                    slot.read_waker.take()
                });
                if let Some(waker) = waker {
                    waker.wake();
                }
            }
            Command::Psh => {
                let mut data = BytesMut::zeroed(usize::from(header.length));
                read.read_exact(&mut data).await?;
                let mut state = shared.lock();
                state.last_received = deadline(Duration::ZERO);
                let length = data.len();
                let waker = match state.streams.get_mut(&id) {
                    // Bytes for a stream that is gone or finished cost no buffer room.
                    Some(slot) if !slot.peer_fin && !slot.dropped && length > 0 => {
                        slot.push(data);
                        let waker = slot.read_waker.take();
                        state.buffered += length;
                        waker
                    }
                    _ => None,
                };
                drop(state);
                if let Some(waker) = waker {
                    waker.wake();
                }
            }
            Command::Upd => {
                let mut payload = [0u8; UPD_LEN];
                read.read_exact(&mut payload).await?;
                let [a, b, c, d, e, f, g, h] = payload;
                let waker = shared.lock().streams.get_mut(&id).and_then(|slot| {
                    slot.consumed = u32::from_le_bytes([a, b, c, d]);
                    slot.window = u32::from_le_bytes([e, f, g, h]);
                    slot.write_waker.take()
                });
                if let Some(waker) = waker {
                    waker.wake();
                }
            }
        }
    }
}

/// Waits while the receive buffer or the accept backlog is full, as the Go library does before
/// each frame. The overshoot is at most one frame.
async fn wait_for_room(shared: &Shared) {
    loop {
        let room = shared.room.notified();
        {
            let mut state = shared.lock();
            if state.buffered < shared.config.max_receive_buffer
                && state.accept.len() < ACCEPT_BACKLOG
            {
                if state.paused {
                    state.paused = false;
                    state.last_received = deadline(Duration::ZERO);
                }
                return;
            }
            state.paused = true;
        }
        room.await;
    }
}

async fn send<W: AsyncWrite + Unpin>(shared: Arc<Shared>, mut write: W) -> io::Result<()> {
    let mut batch = BytesMut::with_capacity(BATCH + HEADER);
    let mut in_batch = Vec::new();
    loop {
        gather(&shared, &mut batch, &mut in_batch);
        if batch.is_empty() {
            shared.sendable.notified().await;
            continue;
        }
        let written = async {
            write.write_all(&batch).await?;
            write.flush().await
        };
        if let Err(error) = written.await {
            // Only writing ends here. `receive` ends the session when the input does, or
            // `keepalive` when the peer falls silent.
            shared.fail_writes(error.kind());
            std::future::pending::<()>().await;
        }
        batch.clear();
        let mut wakers = Vec::new();
        {
            let mut state = shared.lock();
            for id in in_batch.drain(..) {
                if let Some(slot) = state.streams.get_mut(&id) {
                    slot.unwritten -= 1;
                    if slot.unwritten == 0 {
                        wakers.extend(slot.flush_waker.take());
                        if slot.finished() {
                            state.streams.remove(&id);
                        }
                    }
                }
            }
        }
        wakers.into_iter().for_each(std::task::Waker::wake);
    }
}

/// Fills one transport write: keepalive, then every SYN and window update, then data in turn.
fn gather(shared: &Shared, batch: &mut BytesMut, in_batch: &mut Vec<u32>) {
    let mut wakers = Vec::new();
    let mut state = shared.lock();
    if std::mem::take(&mut state.nop) {
        frame::put(batch, Command::Nop, 0, &[]);
    }
    while let Some(id) = state.control.pop_front() {
        let Some(slot) = state.streams.get_mut(&id) else {
            continue;
        };
        slot.in_control = false;
        if std::mem::take(&mut slot.syn_pending) {
            frame::put(batch, Command::Syn, id, &[]);
        }
        if std::mem::take(&mut slot.update_pending) {
            let window = shared.config.max_stream_buffer;
            frame::put_update(batch, id, slot.read_total, window);
        }
    }
    while batch.len() < BATCH {
        let Some(id) = state.ready.pop_front() else {
            break;
        };
        let Some(slot) = state.streams.get_mut(&id) else {
            continue;
        };
        if let Some(data) = slot.queued.pop_front() {
            frame::put(batch, Command::Psh, id, &data);
            in_batch.push(id);
            wakers.extend(slot.write_waker.take());
        } else if slot.write_closed && !slot.fin_sent {
            slot.fin_sent = true;
            frame::put(batch, Command::Fin, id, &[]);
            in_batch.push(id);
        }
        if !slot.queued.is_empty() || (slot.write_closed && !slot.fin_sent) {
            state.ready.push_back(id);
        } else {
            slot.in_ready = false;
        }
    }
    drop(state);
    wakers.into_iter().for_each(std::task::Waker::wake);
}

/// Sends a NOP each interval and ends the session after `keep_alive_timeout` of silence.
async fn keepalive(shared: Arc<Shared>) -> io::Result<()> {
    let config = shared.config;
    let mut ping = interval(config.keep_alive_interval);
    let mut check = interval(config.keep_alive_interval / 10);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    check.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping.tick().await;
    loop {
        tokio::select! {
            _ = ping.tick() => {
                shared.lock().nop = true;
                shared.sendable.notify_one();
            }
            _ = check.tick() => {
                let state = shared.lock();
                if !state.paused && state.last_received.elapsed() >= config.keep_alive_timeout {
                    drop(state);
                    shared.fail(io::ErrorKind::TimedOut, "peer silent");
                    return Ok(());
                }
            }
        }
    }
}
