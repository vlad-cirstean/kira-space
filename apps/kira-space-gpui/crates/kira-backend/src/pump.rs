//! Moves one event queue into another, so that a reply can wait until what was sent before it is
//! queued ([`Call::after`](crate::Call::after)).

use std::future::poll_fn;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;

use futures_util::StreamExt;

use crate::message::{Event, Events};

/// Events [`Pump::run`] moves before it lets other work of its thread run.
const BATCH: usize = 64;

/// The one mover from a source queue to a sink queue. Clones are the same mover.
#[derive(Clone)]
pub struct Pump(Arc<Mutex<Ends>>);

struct Ends {
    /// Pinned: it is polled as a stream.
    source: Pin<Box<Events>>,
    sink: async_channel::Sender<Event>,
}

/// Holds back every move of its pump.
pub(crate) struct Held<'a> {
    _ends: MutexGuard<'a, Ends>,
}

impl Pump {
    /// Nothing else may receive from `source`, or order is lost.
    pub fn new(source: Events, sink: async_channel::Sender<Event>) -> Self {
        Self(Arc::new(Mutex::new(Ends {
            source: Box::pin(source),
            sink,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Ends> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn hold(&self) -> Held<'_> {
        Held { _ends: self.lock() }
    }

    /// Moves what is queued now.
    pub fn drain(&self) {
        let ends = self.lock();
        // Counted first, so a busy source cannot keep the caller here.
        for _ in 0..ends.source.len() {
            let Ok(event) = ends.source.try_recv() else {
                return;
            };
            // It fails only when the sink's receivers are gone.
            ends.sink.try_send(event).ok();
        }
    }

    /// Takes each event and queues it under the same lock, so `drain` never misses one in between.
    fn poll(&self, context: &mut Context<'_>) -> Poll<bool> {
        for _ in 0..BATCH {
            let mut ends = self.lock();
            match ends.source.poll_next_unpin(context) {
                Poll::Ready(Some(event)) => {
                    if ends.sink.try_send(event).is_err() {
                        return Poll::Ready(false);
                    }
                }
                Poll::Ready(None) => return Poll::Ready(true),
                Poll::Pending => return Poll::Pending,
            }
        }
        context.waker().wake_by_ref();
        Poll::Pending
    }

    /// Moves events as they come. Ends with `true` when the source closed, `false` when the sink
    /// did.
    pub async fn run(&self) -> bool {
        poll_fn(|context| self.poll(context)).await
    }

    /// [`Pump::run`] on the calling thread, for code with no runtime.
    pub fn run_blocking(&self) -> bool {
        struct Unpark(Thread);
        impl Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        loop {
            match self.poll(&mut context) {
                Poll::Ready(source_closed) => return source_closed,
                Poll::Pending => std::thread::park(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(number: usize) -> Event {
        Event {
            channel: number.to_string(),
            window: None,
            focused: false,
            payload: kira_wire::Json::Null,
        }
    }

    #[test]
    fn drains_beside_a_running_pump_keep_order_and_miss_nothing() {
        let (tx, source) = async_channel::unbounded();
        let (sink, moved) = async_channel::unbounded();
        let pump = Pump::new(source, sink);
        let runner = pump.clone();
        let running = std::thread::spawn(move || runner.run_blocking());
        let mut got = Vec::new();
        for number in 0..20_000 {
            tx.try_send(event(number)).unwrap();
            if number % 7 == 0 {
                pump.drain();
                got.extend(std::iter::from_fn(|| moved.try_recv().ok()));
                assert_eq!(
                    got.len(),
                    number + 1,
                    "an event sent before the drain is queued"
                );
            }
        }
        drop(tx);
        assert!(running.join().unwrap());
        got.extend(std::iter::from_fn(|| moved.try_recv().ok()));
        let order: Vec<_> = (0..20_000).map(|number| number.to_string()).collect();
        assert_eq!(
            got.into_iter()
                .map(|event| event.channel)
                .collect::<Vec<_>>(),
            order
        );
    }
}
