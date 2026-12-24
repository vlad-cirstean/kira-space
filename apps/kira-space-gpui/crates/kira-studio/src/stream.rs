//! [`Engine`] over the `engine` named stream: one JSON request, one FlatBuffers reply.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Entity, Global, Task};
use kira_backend::CallError;
use kira_backend::message::StreamName;
use kira_core::log;
use kira_core::streams::{Inbound, Request, StreamProtocol, StreamSignal, Streams};
use serde_json::{Value, json};

use crate::engine::{self, Engine, EngineError};
use crate::frame::{self, CacheStats, Frame, Head, Payload};

/// What every operation that is not a data operation gets; a data operation has no timeout.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Replies and pushed events stay raw frames: [`crate::frame::decode`] reads them.
pub struct EngineProtocol;

impl StreamProtocol for EngineProtocol {
    type Item = Vec<u8>;
    const NAME: StreamName = StreamName::Engine;

    fn decode(message: Vec<u8>) -> Inbound<Vec<u8>> {
        match frame::head(&message) {
            Ok(Head::Response(id)) => match u64::try_from(id) {
                Ok(id) => Inbound::Reply {
                    id,
                    item: message,
                    last: true,
                },
                Err(_) => Inbound::Ignored,
            },
            Ok(Head::Event) => Inbound::Push(message),
            // A corrupt frame names no request to fail.
            Err(_) => Inbound::Ignored,
        }
    }

    fn cancel(_id: u64) -> Option<Vec<u8>> {
        None
    }
}

fn failed(message: impl Into<String>) -> EngineError {
    EngineError {
        code: String::new(),
        message: message.into(),
        details: None,
    }
}

struct StreamEngine {
    streams: Entity<Streams<EngineProtocol>>,
}

fn has_timeout(op: &str) -> bool {
    matches!(
        op,
        "data:invalidate" | "cache:stats" | "cache:clear" | "ping"
    )
}

async fn reply(request: Request<EngineProtocol>) -> Result<Vec<u8>, EngineError> {
    match request.next().await {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) | Err(_) => Err(failed("engine stream closed before this request answered")),
    }
}

impl Engine for StreamEngine {
    fn request(
        &self,
        op: &str,
        payload: Value,
        cx: &mut App,
    ) -> Task<Result<Vec<u8>, EngineError>> {
        let sent = self.streams.update(cx, |streams, cx| {
            streams.request(
                |id| {
                    json!({ "kind": "req", "id": id, "op": op, "payload": payload })
                        .to_string()
                        .into_bytes()
                },
                cx,
            )
        });
        let request = match sent {
            Ok(request) => request,
            Err(CallError::Remote(error)) => {
                return Task::ready(Err(EngineError {
                    code: error.code,
                    message: error.message,
                    details: error.details,
                }));
            }
            Err(error) => return Task::ready(Err(failed(error.to_string()))),
        };
        if !has_timeout(op) {
            return cx.spawn(async move |_| reply(request).await);
        }
        let (first, outcome) = async_channel::bounded(2);
        let timer = cx.background_executor().timer(TIMEOUT);
        let op = op.to_owned();
        cx.spawn(async move |cx| {
            let late = first.clone();
            let _timeout = cx.background_spawn(async move {
                timer.await;
                late.try_send(Err(failed(format!("{op}: no answer in time"))))
                    .ok();
            });
            let _answer = cx.spawn(async move |_| {
                first.try_send(reply(request).await).ok();
            });
            outcome
                .recv()
                .await
                .unwrap_or_else(|_| Err(failed("engine stream closed")))
        })
    }
}

/// The page cache's last reported usage, `None` until the engine says.
struct CacheUsage(Entity<Option<CacheStats>>);

impl Global for CacheUsage {}

/// The store of [`CacheStats`]; observe it to follow the engine's reports.
pub fn cache_stats(cx: &mut App) -> Entity<Option<CacheStats>> {
    if let Some(usage) = cx.try_global::<CacheUsage>() {
        return usage.0.clone();
    }
    let usage = cx.new(|_| None);
    cx.set_global(CacheUsage(usage.clone()));
    usage
}

pub fn set_cache_stats(stats: CacheStats, cx: &mut App) {
    cache_stats(cx).update(cx, |held, cx| {
        *held = Some(stats);
        cx.notify();
    });
}

/// Installs the engine port once and opens its stream, which carries the engine's own reports.
pub fn install(cx: &mut App) {
    if engine::engine(cx).is_some() {
        return;
    }
    let streams: Entity<Streams<EngineProtocol>> = cx.new(|_| Streams::default());
    cx.subscribe(&streams, |_, signal, cx| {
        let StreamSignal::Push(bytes) = signal else {
            return;
        };
        if let Ok(Frame::Event {
            payload: Payload::Cache(stats),
            ..
        }) = frame::decode(bytes)
        {
            set_cache_stats(stats, cx);
        }
    })
    .detach();
    if let Err(error) = streams.update(cx, |streams, cx| streams.connect(cx)) {
        log::warn("engine", "cannot open the stream", Some(&error));
    }
    engine::install(Rc::new(StreamEngine { streams }), cx);
}
