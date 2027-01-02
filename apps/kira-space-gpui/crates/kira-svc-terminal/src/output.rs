//! One terminal's output on its way to its window: chunks are gathered into batches, and a batch
//! goes through the hold.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use kira_service::Batch;
use kira_wire::terminal::Event;
use tokio::sync::oneshot;

use crate::backend::{Exit, OnData};
use crate::hold::Delivery;
use crate::registry::Outlet;
use crate::session::Finish;

const INTERVAL: Duration = Duration::from_millis(16);
const MAX_BATCH: usize = 64 * 1024;

/// Sees each chunk before it is batched. It must not block.
pub(crate) type Tap = Box<dyn FnMut(&[u8]) + Send>;

pub(crate) struct Pipe {
    pub(crate) on_data: OnData,
    pub(crate) finish: Finish,
    /// Sends the batches. The caller drives it, or `finish` never resolves.
    pub(crate) flush: BoxFuture<'static, ()>,
}

/// `after` runs once the exit is sent.
pub(crate) fn pipe(
    outlet: Outlet,
    mut tap: Option<Tap>,
    after: Option<Box<dyn FnOnce() + Send>>,
) -> Pipe {
    let (batch, flushing) = Batch::new(
        INTERVAL,
        MAX_BATCH,
        Bytes::len,
        move |chunks: Vec<Bytes>, exit: Option<Exit>| outlet.send(joined(chunks), exit),
    );
    let batch = Arc::new(batch);
    let (sent, last) = oneshot::channel::<()>();
    let pushed = batch.clone();
    Pipe {
        on_data: Box::new(move |data| {
            if let Some(tap) = &mut tap {
                tap(&data);
            }
            pushed.push(data);
        }),
        finish: Box::new(move |exit| {
            batch.finish(exit);
            Box::pin(async move {
                // Dropped with the flush only when the backend ends.
                last.await.ok();
                if let Some(after) = after {
                    after();
                }
            })
        }),
        flush: Box::pin(async move {
            flushing.await;
            sent.send(()).ok();
        }),
    }
}

fn joined(mut chunks: Vec<Bytes>) -> Bytes {
    if chunks.len() == 1 {
        return chunks.pop().unwrap_or_default();
    }
    chunks.concat().into()
}

pub(crate) fn event(terminal_id: &str, delivery: Delivery) -> Event {
    let mut event = Event::output(terminal_id, STANDARD.encode(&delivery.data));
    event.end = delivery.end;
    match delivery.exit {
        Some(exit) => event.with_exit(exit.code(), exit.error().to_owned()),
        None => event,
    }
}
