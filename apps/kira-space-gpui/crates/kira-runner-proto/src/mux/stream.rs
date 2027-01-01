//! One stream. `shutdown` closes the write side only; dropping closes both.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::{Buf, Bytes};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::state::{QUEUED_FRAMES, Shared};

pub struct Stream {
    shared: Arc<Shared>,
    id: u32,
}

impl Stream {
    pub(crate) fn new(shared: Arc<Shared>, id: u32) -> Stream {
        Stream { shared, id }
    }

    pub fn id(&self) -> u32 {
        self.id
    }
}

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "stream is gone")
}

impl AsyncRead for Stream {
    /// Buffered bytes stay readable after the session ends; a clean end needs the peer's FIN.
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if out.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        let mut state = self.shared.lock();
        let Some(slot) = state.streams.get_mut(&self.id) else {
            return Poll::Ready(Err(gone()));
        };
        let mut taken = 0;
        while let Some(chunk) = slot.received.front_mut() {
            let n = chunk.len().min(out.remaining());
            out.put_slice(&chunk[..n]);
            chunk.advance(n);
            taken += n;
            if chunk.is_empty() {
                slot.received.pop_front();
            }
            if out.remaining() == 0 {
                break;
            }
        }
        if taken == 0 {
            if slot.peer_fin {
                return Poll::Ready(Ok(()));
            }
            slot.read_waker = Some(cx.waker().clone());
            if let Err(e) = state.check() {
                return Poll::Ready(Err(e));
            }
            return Poll::Pending;
        }
        let first = slot.read_total == 0;
        let read = taken as u32;
        slot.read_total = slot.read_total.wrapping_add(read);
        slot.unreported = slot.unreported.wrapping_add(read);
        // Report on the first read and every half window, so the writer never waits for us.
        let report = first || slot.unreported >= self.shared.config.max_stream_buffer / 2;
        if report {
            slot.unreported = 0;
            slot.update_pending = true;
        }
        state.buffered -= taken;
        if report {
            state.queue_control(self.id);
        }
        drop(state);
        self.shared.room.notify_one();
        if report {
            self.shared.sendable.notify_one();
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Stream {
    /// Waits while the peer's window is used up.
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut state = self.shared.lock();
        state.check_write()?;
        let Some(slot) = state.streams.get_mut(&self.id) else {
            return Poll::Ready(Err(gone()));
        };
        if slot.write_closed {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "write side closed",
            )));
        }
        if data.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let in_flight = slot.written.wrapping_sub(slot.consumed) as i32;
        if in_flight < 0 {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "peer consumed more than was sent",
            )));
        }
        let window = i64::from(slot.window) - i64::from(in_flight);
        if window <= 0 || slot.queued.len() >= QUEUED_FRAMES {
            slot.write_waker = Some(cx.waker().clone());
            return Poll::Pending;
        }
        let n = data
            .len()
            .min(window as usize)
            .min(self.shared.config.max_frame_size);
        slot.queued.push_back(Bytes::copy_from_slice(&data[..n]));
        slot.written = slot.written.wrapping_add(n as u32);
        slot.unwritten += 1;
        state.queue_ready(self.id);
        drop(state);
        self.shared.sendable.notify_one();
        Poll::Ready(Ok(n))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut state = self.shared.lock();
        let Some(slot) = state.streams.get_mut(&self.id) else {
            return Poll::Ready(Ok(()));
        };
        if slot.unwritten == 0 {
            return Poll::Ready(Ok(()));
        }
        slot.flush_waker = Some(cx.waker().clone());
        state.check_write()?;
        Poll::Pending
    }

    /// Half-close: the read side stays open.
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.shared.lock().close_write(self.id);
        self.shared.sendable.notify_one();
        self.poll_flush(cx)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        let Some(slot) = state.streams.get_mut(&self.id) else {
            return;
        };
        slot.dropped = true;
        let unread: usize = slot.received.drain(..).map(|chunk| chunk.len()).sum();
        state.buffered -= unread;
        state.close_write(self.id);
        if state
            .streams
            .get(&self.id)
            .is_some_and(|slot| slot.finished() && slot.unwritten == 0)
        {
            state.streams.remove(&self.id);
        }
        drop(state);
        self.shared.room.notify_one();
        self.shared.sendable.notify_one();
    }
}
