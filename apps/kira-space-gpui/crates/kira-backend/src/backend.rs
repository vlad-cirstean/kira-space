//! The trait the app sees. The sidecar and the fake implement it.

use std::fmt;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::{Either, select};
use kira_wire::hostcall::{CloseAnswer, OsEvent, WindowState};
use kira_wire::{Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::frame::Lane;
use crate::host::HostCalls;
use crate::message::{Events, StreamName, WireError};
use crate::pump::Pump;

/// The largest message on the JSON lanes.
pub(crate) const MAX_JSON_MESSAGE: usize = 64 << 20;
/// The largest result message of a call to `method`. Keep in step with Go's `sidecar.ResultLimit`.
pub(crate) fn result_limit(method: &str) -> usize {
    match method {
        // A body of up to settings' api.maxResponseMb (2048), each byte at most 6 in JSON, plus
        // the rest of the response.
        "HttpService.Send" => 6 * (2048 << 20) + MAX_JSON_MESSAGE,
        _ => MAX_JSON_MESSAGE,
    }
}

/// The largest message of a lane. Each stream takes what the web stream takes: an engine data frame
/// up to 64 MiB, a git graph frame up to 32 MiB.
pub(crate) const fn lane_limit(lane: Lane) -> usize {
    match lane {
        Lane::GitGraph => 32 << 20,
        Lane::Engine | Lane::Control | Lane::Event | Lane::Host => MAX_JSON_MESSAGE,
    }
}

/// The largest message of a stream, in either direction.
pub const fn stream_limit(name: StreamName) -> usize {
    lane_limit(stream_lane(name))
}

/// The lane that carries the messages of a stream.
pub(crate) const fn stream_lane(name: StreamName) -> Lane {
    match name {
        StreamName::Engine => Lane::Engine,
        StreamName::GitGraph => Lane::GitGraph,
    }
}

/// The Go backend. Every method returns at once, except [`Stream::send`] under back-pressure and
/// `shutdown`.
pub trait Backend: Send + Sync {
    /// `args` is the JSON array of the method's arguments. Prefer `call` on `dyn Backend`.
    fn call_raw(&self, method: &str, args: Json) -> Call<Json>;

    /// Push events in the order the backend sent them; an event sent before a result is queued
    /// before that result is delivered. All clones share one queue, so one consumer fans out. It
    /// closes when the backend is gone.
    fn events(&self) -> Events;

    fn open_stream(&self, name: StreamName) -> Result<Stream, CallError>;

    /// Answers the backend's host calls from now on. Without a server they get `E_UNAVAILABLE`.
    fn serve_host(&self, calls: Arc<dyn HostCalls>);

    /// Reports a window change. A close request goes through `request_close`.
    fn report_window(&self, state: WindowState);

    /// Passes an OS message on. One with no shell behind it drops it.
    fn report_os(&self, _: OsEvent) {}

    /// Reports that window `key` asks to close; resolves after the backend's flush handshake.
    fn request_close(&self, key: &str) -> Call<CloseAnswer>;

    /// Whether the backend ended or is ending: what it is told from now on is lost.
    fn is_gone(&self) -> bool {
        false
    }

    /// The same path as the menu Quit.
    fn quit(&self);

    /// Ends the backend and fails everything still waiting. Blocks up to the close grace time.
    fn shutdown(&self);

    /// [`Backend::shutdown`] that takes no longer than `grace`, where an end can be cut short.
    fn shutdown_within(&self, _grace: Duration) {
        self.shutdown();
    }
}

impl dyn Backend {
    pub fn call<A: Serialize, R: DeserializeOwned>(
        &self,
        method: Method<A, R>,
        args: A,
    ) -> Call<R> {
        match serde_json::to_value(args) {
            Ok(args) => self.call_raw(method.name(), args).typed(),
            Err(error) => Call::ready(Err(CallError::Encode(error.to_string()))),
        }
    }
}

/// The backend ended, or was never there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackendGone {
    pub reason: String,
    /// The end of the child's stderr.
    pub stderr: String,
}

impl fmt::Display for BackendGone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)?;
        if !self.stderr.is_empty() {
            write!(f, "\nbackend stderr:\n{}", self.stderr)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CallError {
    /// The backend refused or failed the call.
    Remote(WireError),
    BackendGone(BackendGone),
    /// The arguments are over the message limit.
    TooLarge,
    Encode(String),
    /// The result does not fit the method's type.
    Decode(String),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Remote(error) => write!(f, "{}: {}", error.code, error.message),
            Self::BackendGone(gone) => write!(f, "backend gone: {gone}"),
            Self::TooLarge => f.write_str("call arguments too large"),
            Self::Encode(why) => write!(f, "call arguments: {why}"),
            Self::Decode(why) => write!(f, "call result: {why}"),
        }
    }
}

impl std::error::Error for CallError {}

/// A result still as JSON text: the caller decodes it, once.
pub(crate) type Reply = Result<Vec<u8>, CallError>;
type Cancel = Box<dyn FnOnce() + Send + Sync>;

/// One call in flight: await it, or `wait_blocking`. Dropping it before the answer cancels it.
#[must_use = "dropping a call cancels it"]
pub struct Call<R> {
    reply: async_channel::Receiver<Reply>,
    cancel: Option<Cancel>,
    /// Emptied before the answer is handed over, in the order added.
    after: Vec<Pump>,
    result: PhantomData<fn() -> R>,
}

/// The answering end of a [`Call`].
pub struct Replier(async_channel::Sender<Reply>);

impl Replier {
    /// Answers with the result's JSON text, or why there is none. `false` when the call was
    /// dropped.
    pub fn send(self, reply: Result<Vec<u8>, CallError>) -> bool {
        self.0.try_send(reply).is_ok()
    }
}

impl<R> Call<R> {
    /// A call and the end that answers it. `on_drop` cancels the work: it runs when the call is
    /// dropped before an answer arrived.
    pub fn pair(on_drop: impl FnOnce() + Send + Sync + 'static) -> (Replier, Self) {
        let (tx, reply) = async_channel::bounded(1);
        let call = Self {
            reply,
            cancel: Some(Box::new(on_drop)),
            after: Vec::new(),
            result: PhantomData,
        };
        (Replier(tx), call)
    }

    /// A call that is already answered with `value`.
    #[cfg(feature = "fake")]
    pub(crate) fn answered(value: &Json) -> Self {
        Self::ready(serde_json::to_vec(value).map_err(|error| CallError::Encode(error.to_string())))
    }

    /// A call that is already answered.
    pub(crate) fn ready(reply: Reply) -> Self {
        let (tx, rx) = async_channel::bounded(1);
        // A new channel of one has room.
        tx.try_send(reply).ok();
        Self {
            reply: rx,
            cancel: None,
            after: Vec::new(),
            result: PhantomData,
        }
    }

    pub(crate) fn typed<T>(mut self) -> Call<T> {
        Call {
            reply: self.reply.clone(),
            cancel: self.cancel.take(),
            after: std::mem::take(&mut self.after),
            result: PhantomData,
        }
    }

    /// The answer as its JSON text, for passing it on. `cancel` may end it early: it cancels the
    /// work and still waits for the answer. `None` when the cancel left none.
    pub(crate) async fn raw_unless(mut self, cancel: impl Future<Output = ()>) -> Option<Reply> {
        let reply = match select(pin!(self.reply.recv()), pin!(cancel)).await {
            Either::Left((reply, _)) => return Some(self.settle(reply)),
            Either::Right(_) => {
                if let Some(cancel) = self.cancel.take() {
                    cancel();
                }
                self.reply.recv().await
            }
        };
        let left = reply.is_ok();
        let reply = self.settle(reply);
        left.then_some(reply)
    }

    /// What follows the arrival of the answer, before anyone sees it.
    fn settle(&mut self, reply: Result<Reply, async_channel::RecvError>) -> Reply {
        self.cancel = None;
        self.after.iter().for_each(Pump::drain);
        reply.map_err(|_| {
            CallError::BackendGone(BackendGone {
                reason: "call dropped by the backend".into(),
                stderr: String::new(),
            })
        })?
    }

    /// Delivers the answer only once what `pump`'s source holds by then is in its sink, so an
    /// event sent before the result is queued before it.
    pub fn after(mut self, pump: Pump) -> Self {
        self.after.push(pump);
        self
    }
}

impl<R: DeserializeOwned> Call<R> {
    pub async fn wait(mut self) -> Result<R, CallError> {
        let reply = self.reply.recv().await;
        self.finish(reply)
    }

    pub fn wait_blocking(mut self) -> Result<R, CallError> {
        let reply = self.reply.recv_blocking();
        self.finish(reply)
    }

    fn finish(&mut self, reply: Result<Reply, async_channel::RecvError>) -> Result<R, CallError> {
        let value = self.settle(reply)?;
        kira_wire::decode_slice(&value).map_err(|error| CallError::Decode(error.to_string()))
    }
}

impl<R: DeserializeOwned + 'static> IntoFuture for Call<R> {
    type Output = Result<R, CallError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.wait())
    }
}

impl<R> Drop for Call<R> {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take()
            && self.reply.is_empty()
        {
            cancel();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamError {
    Closed,
    /// The message is over the stream limit.
    TooLarge,
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("stream closed"),
            Self::TooLarge => f.write_str("stream message too large"),
        }
    }
}

impl std::error::Error for StreamError {}

/// The backend's side of a [`Stream`].
pub trait StreamSink: Send + Sync {
    /// Takes one message of the stream's owner; may block while the queue is full.
    fn send(&self, message: Vec<u8>) -> Result<(), StreamError>;
    /// The owner dropped the stream.
    fn close(&self);
}

/// One engine or git graph stream of whole messages. Dropping it closes it.
pub struct Stream {
    sink: Box<dyn StreamSink>,
    inbound: async_channel::Receiver<Vec<u8>>,
}

impl Stream {
    /// A stream over `sink`, and the queue of what its owner receives. The stream ends once that
    /// sender and its clones are dropped.
    pub fn pair(sink: impl StreamSink + 'static) -> (async_channel::Sender<Vec<u8>>, Self) {
        let (to_owner, inbound) = async_channel::unbounded();
        let stream = Self {
            sink: Box::new(sink),
            inbound,
        };
        (to_owner, stream)
    }

    /// Blocks while the stream's send queue is full.
    pub fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        self.sink.send(message)
    }

    /// `None` once the stream is closed and drained.
    pub async fn recv(&self) -> Option<Vec<u8>> {
        self.inbound.recv().await.ok()
    }

    pub fn recv_blocking(&self) -> Option<Vec<u8>> {
        self.inbound.recv_blocking().ok()
    }

    /// Closes it while it is still shared: a blocked `send` returns, and `recv` ends once what
    /// arrived is read.
    pub(crate) fn close(&self) {
        self.sink.close();
        self.inbound.close();
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.sink.close();
    }
}
