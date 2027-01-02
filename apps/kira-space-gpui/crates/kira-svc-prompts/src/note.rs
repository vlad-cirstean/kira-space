//! The one lane of desktop notes. Each host call runs on a thread of its own, so two calls at
//! once could swap a show and its clear: one task makes them in turn.
//!
//! A click comes back with the note's id only, so the lane keeps the data of the notes it sent.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::byte_lru::{ByteLru, Options};
use kira_base::sync::lock;
use kira_service::{Clock, Ctx, ServiceError};
use kira_wire::hostcall::{Notification, NotifyClearArgs};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

/// A hanging call holds the ones after it no longer than this.
const LIMIT: Duration = Duration::from_secs(10);
/// How many notes a click can still be answered for, each of size one.
const MAX_SENT: u64 = 256;

enum Order {
    Show(Notification),
    Clear(String),
    /// Answered once the orders before it were made.
    Reached(oneshot::Sender<()>),
}

/// `show` and `clear` only queue an order and never block, so a caller may hold its lock. Orders
/// queued before [`Notes::run`] are sent once it runs.
pub struct Notes {
    orders: UnboundedSender<Order>,
    queued: Mutex<Option<UnboundedReceiver<Order>>>,
    /// What each note was sent with, by its id.
    sent: Mutex<ByteLru<String, BTreeMap<String, String>>>,
}

impl Notes {
    pub fn new(clock: Arc<dyn Clock>) -> Arc<Self> {
        let (orders, queued) = mpsc::unbounded_channel();
        Arc::new(Self {
            orders,
            queued: Mutex::new(Some(queued)),
            sent: Mutex::new(ByteLru::new(
                Options {
                    budget: MAX_SENT,
                    ..Options::default()
                },
                clock,
            )),
        })
    }

    pub fn show(&self, note: Notification) {
        // Before the order, so that a click which beats the answer still finds it.
        lock(&self.sent).set(note.id.clone(), note.data.clone(), 1, ());
        // It fails only when the lane has ended with the backend.
        self.orders.send(Order::Show(note)).ok();
    }

    pub fn clear(&self, id: impl Into<String>) {
        let id = id.into();
        lock(&self.sent).delete(&id);
        self.orders.send(Order::Clear(id)).ok();
    }

    /// Ends once the host was asked for everything queued before, or the lane has ended. It does
    /// not end before [`Notes::run`].
    pub fn sent(&self) -> impl Future<Output = ()> + Send + 'static {
        let (reached, wait) = oneshot::channel();
        self.orders.send(Order::Reached(reached)).ok();
        async {
            wait.await.ok();
        }
    }

    /// What the note `id` was sent with; empty for one this process did not send.
    pub fn data(&self, id: &str) -> BTreeMap<String, String> {
        lock(&self.sent)
            .get(&id.to_owned())
            .cloned()
            .unwrap_or_default()
    }

    /// Starts the lane, once, on the context of the service that owns it.
    pub fn run(&self, ctx: &Ctx) {
        let Some(mut orders) = lock(&self.queued).take() else {
            return;
        };
        let lane = ctx.clone();
        ctx.spawn_essential("desktop notes", async move {
            loop {
                let order = tokio::select! {
                    () = lane.cancelled() => return Ok(()),
                    order = orders.recv() => order,
                };
                let Some(order) = order else { return Ok(()) };
                send(&lane, order).await;
            }
        });
    }
}

async fn send(ctx: &Ctx, order: Order) {
    let call = async {
        match order {
            Order::Reached(reached) => {
                reached.send(()).ok();
                Ok(())
            }
            Order::Show(note) => ctx
                .host()
                .call("notify.show", move |host| host.notify_show(note))
                .await
                .map(drop),
            Order::Clear(id) => ctx
                .host()
                .call("notify.clear", move |host| {
                    host.notify_clear(NotifyClearArgs { id })
                })
                .await
                .map(drop),
        }
    };
    let failed = match tokio::time::timeout(LIMIT, call).await {
        Ok(Ok(())) => return,
        Ok(Err(ServiceError { code, .. })) => code,
        Err(_) => "timed out".to_owned(),
    };
    tracing::debug!(scope = "prompt", code = failed, "desktop note not sent");
}
