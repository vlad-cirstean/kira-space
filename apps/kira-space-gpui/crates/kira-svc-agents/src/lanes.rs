//! Ordered delivery lanes, one per terminal: a slow handler delays only its own terminal.
//!
//! Nothing is spawned here. [`lanes`] answers the sending half and a driver future that runs every
//! lane until the lanes are closed or dropped.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};

use futures_util::StreamExt as _;
use futures_util::stream::FuturesUnordered;
use kira_backend::guard_future;
use kira_base::sync::lock;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

/// The most events a lane holds before a sender waits.
pub const LANE_CAP: usize = 1024;

enum Item<E> {
    Event(E),
    /// Answered once every item before it is handled.
    Barrier(oneshot::Sender<()>),
}

type Lane<E> = (String, mpsc::Receiver<Item<E>>);

struct State<E> {
    lanes: HashMap<String, mpsc::Sender<Item<E>>>,
    /// `None` once closed.
    arrivals: Option<mpsc::UnboundedSender<Lane<E>>>,
}

type Shared<E> = Mutex<State<E>>;

/// The sending half.
pub struct Lanes<E> {
    state: Arc<Shared<E>>,
    drained: CancellationToken,
}

impl<E> Clone for Lanes<E> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            drained: self.drained.clone(),
        }
    }
}

impl<E: Send + 'static> Lanes<E> {
    /// The sender of the lane of `key`, starting the lane when it has none. `None` once closed.
    fn sender(&self, key: &str) -> Option<mpsc::Sender<Item<E>>> {
        let mut state = lock(&self.state);
        let arrivals = state.arrivals.clone()?;
        if let Some(sender) = state.lanes.get(key) {
            return Some(sender.clone());
        }
        let (sender, receiver) = mpsc::channel(LANE_CAP);
        arrivals.send((key.to_owned(), receiver)).ok()?;
        state.lanes.insert(key.to_owned(), sender.clone());
        Some(sender)
    }

    /// Queues `event` after the earlier ones of `key`, waiting while the lane is full. An event of
    /// a closed set is dropped.
    pub async fn enqueue(&self, key: &str, event: E) {
        if let Some(sender) = self.sender(key) {
            // The driver is gone only when nothing handles events any more.
            sender.send(Item::Event(event)).await.ok();
        }
    }

    /// Returns once every event queued before the call is handled.
    pub async fn barrier(&self) {
        let lanes: Vec<_> = lock(&self.state).lanes.values().cloned().collect();
        let mut waits = Vec::new();
        for lane in lanes {
            let (done, wait) = oneshot::channel();
            if lane.send(Item::Barrier(done)).await.is_ok() {
                waits.push(wait);
            }
        }
        for wait in waits {
            wait.await.ok();
        }
    }

    /// Stops the intake and returns once the queued events are handled.
    pub async fn close(&self) {
        {
            let mut state = lock(&self.state);
            state.arrivals = None;
            state.lanes.clear();
        }
        self.drained.cancelled().await;
    }
}

/// Takes the lane of `key` out of the set, unless a sender still holds it.
fn retire<E>(state: &Weak<Shared<E>>, key: &str, receiver: &mpsc::Receiver<Item<E>>) -> bool {
    let Some(state) = state.upgrade() else {
        return false;
    };
    let mut state = lock(&state);
    // Senders are cloned under this lock, so one strong sender is the map's own.
    let idle = receiver.is_empty() && receiver.sender_strong_count() == 1;
    idle && state.lanes.remove(key).is_some()
}

async fn run_lane<E, F, Fut>((key, mut receiver): Lane<E>, state: Weak<Shared<E>>, handle: Arc<F>)
where
    F: Fn(E) -> Fut,
    Fut: Future<Output = ()>,
{
    loop {
        let item = match receiver.try_recv() {
            Ok(item) => item,
            Err(mpsc::error::TryRecvError::Disconnected) => return,
            Err(mpsc::error::TryRecvError::Empty) => {
                if retire(&state, &key, &receiver) {
                    return;
                }
                match receiver.recv().await {
                    Some(item) => item,
                    None => return,
                }
            }
        };
        match item {
            Item::Barrier(done) => {
                done.send(()).ok();
            }
            Item::Event(event) => {
                let handled = guard_future("agent event handler", async { handle(event).await });
                if let Err(error) = handled.await {
                    tracing::error!(scope = "ade", terminal = %key, err = %error.message, "agent hooks: event handler panic");
                }
            }
        }
    }
}

/// Lanes whose events `handle` gets, and the future that drives them.
pub fn lanes<E, F, Fut>(handle: F) -> (Lanes<E>, impl Future<Output = ()> + Send)
where
    E: Send + 'static,
    F: Fn(E) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send,
{
    let (arrivals, mut incoming) = mpsc::unbounded_channel();
    let state = Arc::new(Mutex::new(State {
        lanes: HashMap::new(),
        arrivals: Some(arrivals),
    }));
    let drained = CancellationToken::new();
    let weak = Arc::downgrade(&state);
    let done = drained.clone().drop_guard();
    let handle = Arc::new(handle);
    let driver = async move {
        let _done = done;
        let mut running = FuturesUnordered::new();
        let mut open = true;
        loop {
            tokio::select! {
                biased;
                lane = incoming.recv(), if open => match lane {
                    Some(lane) => running.push(run_lane(lane, weak.clone(), Arc::clone(&handle))),
                    None => open = false,
                },
                Some(()) = running.next(), if !running.is_empty() => {}
                else => break,
            }
        }
    };
    (Lanes { state, drained }, driver)
}

#[cfg(test)]
mod tests;
