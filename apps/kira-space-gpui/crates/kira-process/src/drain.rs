//! Reads out what an exited child left in a pipe or terminal.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use kira_base::clock::deadline;
use tokio::io::{AsyncRead, ReadBuf};
use tokio::task::coop::has_budget_remaining;
use tokio::time::{Instant, Sleep, sleep_until};

/// What is still read after the exit: more than any pipe or terminal holds, so a finished child's
/// tail is whole, and only a process that writes on reaches it.
const TAIL: usize = 1 << 20;

/// Resolves when the child has ended.
pub type Ended = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A child's read side. Once the child ended it gets a grace of waiting for bytes, then reads as
/// ended. Only time spent waiting counts, never time the caller spends on what it read, so output
/// the child already wrote is read however slow the caller is.
pub struct Drain<R> {
    inner: R,
    ended: Option<Ended>,
    /// Grace not yet spent waiting.
    left: Duration,
    /// The start of the wait in progress.
    since: Option<Instant>,
    timer: Option<Pin<Box<Sleep>>>,
    /// Bytes read since the exit.
    after: usize,
    cut: bool,
}

impl<R> Drain<R> {
    pub fn new(inner: R, ended: Ended, grace: Duration) -> Self {
        Self {
            inner,
            ended: Some(ended),
            left: grace,
            since: None,
            timer: None,
            after: 0,
            cut: false,
        }
    }
}

impl<R> Drain<R> {
    /// Whether reading ended because the other end was still held, not because it closed.
    pub fn was_cut(&self) -> bool {
        self.cut || self.after >= TAIL
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for Drain<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if let Some(ended) = this.ended.as_mut()
            && ended.as_mut().poll(cx).is_ready()
        {
            this.ended = None;
        }
        let exited = this.ended.is_none();
        if this.cut || this.after >= TAIL {
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        if let Poll::Ready(read) = Pin::new(&mut this.inner).poll_read(cx, buf) {
            if let Some(since) = this.since.take() {
                this.left = this.left.saturating_sub(since.elapsed());
            }
            this.timer = None;
            if exited {
                this.after = this.after.saturating_add(buf.filled().len() - before);
            }
            return Poll::Ready(read);
        }
        if !exited {
            return Poll::Pending;
        }
        // A wait that was in progress at the exit counts from here.
        let since = *this.since.get_or_insert_with(|| deadline(Duration::ZERO));
        let left = this.left;
        let timer = this
            .timer
            .get_or_insert_with(|| Box::pin(sleep_until(since + left)));
        // A task out of budget gets `Pending` with data still there.
        if timer.as_mut().poll(cx).is_ready() && has_budget_remaining() {
            this.cut = true;
            return Poll::Ready(Ok(()));
        }
        Poll::Pending
    }
}
