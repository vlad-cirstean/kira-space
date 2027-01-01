//! Output pushed item by item, handed on in batches: after an interval from the first item, or at
//! once past a size cap.

use std::future::{Future, pending};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};

use crate::clock::deadline;

enum Message<T, F> {
    Item(T),
    Finish(F),
}

/// The pushing end. A push never waits for a flush.
pub struct Batch<T, F> {
    inbox: mpsc::UnboundedSender<Message<T, F>>,
}

impl<T: Send + 'static, F: Send + 'static> Batch<T, F> {
    /// `flush` gets each batch in order, and `Some` end value with the last one only. The caller
    /// spawns the returned future, which ends after that batch, or when every handle is dropped.
    pub fn new(
        interval: Duration,
        max_size: usize,
        size_of: impl Fn(&T) -> usize + Send + 'static,
        flush: impl FnMut(Vec<T>, Option<F>) + Send + 'static,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let (inbox, received) = mpsc::unbounded_channel();
        (
            Self { inbox },
            run(received, interval, max_size, size_of, flush),
        )
    }

    /// Dropped after [`Batch::finish`].
    pub fn push(&self, item: T) {
        // The future ended: nothing follows the last batch.
        self.inbox.send(Message::Item(item)).ok();
    }

    /// The last flush, sent even with nothing pending. A second one does nothing.
    pub fn finish(&self, end: F) {
        self.inbox.send(Message::Finish(end)).ok();
    }
}

async fn due(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => pending().await,
    }
}

async fn run<T, F>(
    mut inbox: mpsc::UnboundedReceiver<Message<T, F>>,
    interval: Duration,
    max_size: usize,
    size_of: impl Fn(&T) -> usize,
    mut flush: impl FnMut(Vec<T>, Option<F>),
) {
    let mut held = Vec::new();
    let mut size = 0;
    let mut at = None;
    loop {
        tokio::select! {
            // A due batch goes out even while items keep coming.
            biased;
            () = due(at) => {}
            message = inbox.recv() => match message {
                Some(Message::Item(item)) => {
                    size += size_of(&item);
                    held.push(item);
                    at.get_or_insert_with(|| deadline(interval));
                    if size < max_size {
                        continue;
                    }
                }
                Some(Message::Finish(end)) => {
                    flush(held, Some(end));
                    return;
                }
                None => {
                    if !held.is_empty() {
                        flush(held, None);
                    }
                    return;
                }
            },
        }
        flush(std::mem::take(&mut held), None);
        size = 0;
        at = None;
    }
}
