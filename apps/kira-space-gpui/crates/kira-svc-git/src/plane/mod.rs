//! The graph data plane: any number of chunk streams over one stream of the app, each sending only
//! as far as its credit goes, so that a slow view holds back the walk and no queue grows.

mod credit;
mod frame;

use std::collections::HashMap;
use std::sync::Arc;

use futures_util::stream::{FuturesUnordered, StreamExt as _};
use kira_messages::messages::catalog::backend::SPACE_GIT_GRAPH_FRAME_TOO_LARGE_BODY;
use kira_service::{BoxFuture, Ctx, ServerStream, ServiceError};
use kira_wire::{Json, codes};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use self::credit::Credit;
pub(crate) use self::frame::known_fields;

/// The largest chunk frame.
pub const MAX_FRAME: usize = 32 << 20;
/// Frames that wait to be handed to the app's stream.
const QUEUE: usize = 16;

/// Serves what an `open` frame asks for.
pub trait GraphSource: Send + Sync + 'static {
    /// Sends the chunks of one stream; its error ends the stream with it. `ctx` is cancelled when
    /// the app cancels the stream or goes.
    fn open(
        &self,
        ctx: Ctx,
        window: String,
        params: Json,
        chunks: Chunks,
    ) -> BoxFuture<'static, Result<(), ServiceError>>;
}

/// Where one stream's chunks go.
pub struct Chunks {
    ctx: Ctx,
    id: i64,
    credit: Arc<Credit>,
    queue: mpsc::Sender<Vec<u8>>,
    max_frame: usize,
}

impl Chunks {
    /// Waits for credit, then for room.
    ///
    /// # Errors
    ///
    /// `E_CANCELLED` once the stream is over, `E_FRAME_TOO_LARGE` for a chunk past the limit.
    pub async fn send(&self, header: Json, blob: &[u8]) -> Result<(), ServiceError> {
        let over = || ServiceError::new(codes::CANCELLED, "graphplane: the stream is over");
        let granted = async {
            self.credit.take().await;
        };
        tokio::select! {
            biased;
            () = self.ctx.cancelled() => return Err(over()),
            () = granted => {}
        }
        let frame = frame::chunk(self.id, header, blob)?;
        if frame.len() > self.max_frame {
            return Err(ServiceError::text(
                codes::FRAME_TOO_LARGE,
                SPACE_GIT_GRAPH_FRAME_TOO_LARGE_BODY.text(),
            ));
        }
        tokio::select! {
            biased;
            () = self.ctx.cancelled() => Err(over()),
            sent = self.queue.send(frame) => sent.map_err(|_| over()),
        }
    }
}

struct Live {
    credit: Arc<Credit>,
    stop: CancellationToken,
    /// Tells a stream from a later one of the same id.
    generation: u64,
}

type Ended = BoxFuture<'static, (i64, u64, Result<(), ServiceError>)>;

struct Plane {
    ctx: Ctx,
    source: Arc<dyn GraphSource>,
    max_frame: usize,
    queue: mpsc::Sender<Vec<u8>>,
    live: HashMap<i64, Live>,
    running: FuturesUnordered<Ended>,
    opened: u64,
}

/// Serves the app's graph stream until it closes, then ends every stream of it and waits for them.
pub async fn serve(
    ctx: Ctx,
    mut stream: ServerStream,
    source: Arc<dyn GraphSource>,
    max_frame: usize,
) {
    let (queue, mut queued) = mpsc::channel(QUEUE);
    let mut plane = Plane {
        ctx: ctx.clone(),
        source,
        max_frame,
        queue,
        live: HashMap::new(),
        running: FuturesUnordered::new(),
        opened: 0,
    };
    loop {
        let sent = tokio::select! {
            () = ctx.cancelled() => break,
            Some(frame) = queued.recv() => stream.send(frame),
            Some((id, generation, result)) = plane.running.next(), if !plane.running.is_empty() => {
                // Its chunks go before its end.
                let mut sent = Ok(());
                while let Ok(frame) = queued.try_recv() {
                    sent = sent.and(stream.send(frame));
                }
                match plane.finished(id, generation) {
                    true => sent.and(stream.send(frame::end(id, result.err()))),
                    false => sent,
                }
            }
            message = stream.recv() => match message {
                Some(message) => match plane.take(&message) {
                    Some(answer) => stream.send(answer),
                    None => Ok(()),
                },
                None => break,
            },
        };
        if sent.is_err() {
            break;
        }
    }
    for live in plane.live.values() {
        live.stop.cancel();
    }
    drop(queued);
    while plane.running.next().await.is_some() {}
}

impl Plane {
    /// Forgets the stream that ended; false for one that was cancelled, which gets no end.
    fn finished(&mut self, id: i64, generation: u64) -> bool {
        let current = self
            .live
            .get(&id)
            .is_some_and(|live| live.generation == generation);
        if current {
            self.live.remove(&id);
        }
        current
    }

    fn stop(&mut self, id: i64) {
        if let Some(live) = self.live.remove(&id) {
            live.stop.cancel();
        }
    }

    /// Acts on one frame of the app; the answer, if it has one at once.
    fn take(&mut self, message: &[u8]) -> Option<Vec<u8>> {
        let read = frame::read(message).and_then(|read| match read.t.as_str() {
            "open" | "credit" | "cancel" => Ok(read),
            unknown => Err(frame::Refused {
                id: Some(read.id),
                why: format!("unknown frame type \"{unknown}\""),
            }),
        });
        let read = match read {
            Ok(read) => read,
            Err(refused) => {
                tracing::error!(scope = "graphplane", why = %refused.why, "bad request frame");
                let id = refused.id?;
                self.stop(id);
                let why = format!("graphplane: bad request frame: {}", refused.why);
                return Some(frame::end(
                    id,
                    Some(ServiceError::new(codes::BAD_REQUEST, why)),
                ));
            }
        };
        match read.t.as_str() {
            "credit" => {
                if let Some(live) = self.live.get(&read.id) {
                    live.credit.grant(read.n);
                }
            }
            "cancel" => self.stop(read.id),
            _ if self.live.contains_key(&read.id) => {
                let twice = ServiceError::contract("graphplane: stream id is already live");
                return Some(frame::end(read.id, Some(twice)));
            }
            _ => self.open(read.id, read.window_key, read.params, read.credit),
        }
        None
    }

    fn open(&mut self, id: i64, window: String, params: Json, granted: i64) {
        let credit = Arc::new(Credit::new());
        credit.grant(granted);
        let (ctx, stop) = self.ctx.cancellable();
        self.opened += 1;
        let generation = self.opened;
        let chunks = Chunks {
            ctx: ctx.clone(),
            id,
            credit: credit.clone(),
            queue: self.queue.clone(),
            max_frame: self.max_frame,
        };
        let served = self.source.open(ctx, window, params, chunks);
        self.running
            .push(Box::pin(async move { (id, generation, served.await) }));
        self.live.insert(
            id,
            Live {
                credit,
                stop,
                generation,
            },
        );
    }
}
