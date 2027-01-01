//! The hook endpoint: an agent's hook shim posts here, and the event is on disk before the shim
//! gets its answer. A decision hook then waits for the desktop.

use std::collections::{BTreeMap, HashMap};
use std::convert::Infallible;
use std::io;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bytes::Bytes;
use futures_util::FutureExt as _;
use http_body_util::{BodyExt as _, Full, LengthLimitError, Limited};
use hyper::body::Incoming;
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use kira_base::sync::lock;
use kira_process::socket::{Tokens, serve_connections};
use kira_runner_proto::hook_fallback::{FALLBACK_BODY, event_name, is_decision_event};
use kira_runner_proto::payload::MAX_HOOK_BODY;
use serde_json::Value;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::runtime::Spawner;
use crate::sink::{HookError, HookSink, OnSeq};

/// The terminal id, equal to the runner session id.
const TERMINAL_HEADER: &str = "x-kira-terminal";
/// Seconds a decision hook may wait for the desktop.
const TIMEOUT_HEADER: &str = "x-kira-hook-timeout";
const MAX_DECISION_WAIT: Duration = Duration::from_secs(60 * 60);
/// A body past [`MAX_HOOK_BODY`] and up to this is cut down before it is journaled.
const MAX_REQUEST: usize = 4 << 20;
const HEADER_LIMIT: Duration = Duration::from_secs(10);
const SECRET_BYTES: usize = 32;

/// The top-level fields of a hook body that the desktop reads.
const KEPT: [&str; 12] = [
    "hook_event_name",
    "session_id",
    "cwd",
    "tool_name",
    "tool_use_id",
    "notification_type",
    "message",
    "source",
    "reason",
    "last_assistant_message",
    "agent_id",
    "background_tasks",
];

type Waiting = Mutex<HashMap<(String, u64), oneshot::Sender<Vec<u8>>>>;

/// A decision hook's place in the waiting table, freed on drop.
struct Slot {
    waiting: Arc<Waiting>,
    terminal: String,
    /// Set once the record has a number, under the table's lock.
    seq: Arc<OnceLock<u64>>,
    reply: oneshot::Receiver<Vec<u8>>,
}

impl Slot {
    /// The slot, and what claims it under the record's number. It is claimed before the record
    /// is visible: the desktop's reply may come before the append returns.
    fn new(waiting: &Arc<Waiting>, terminal: &str) -> (Self, OnSeq) {
        let (answer, reply) = oneshot::channel();
        let seq = Arc::new(OnceLock::new());
        let slot = Self {
            waiting: Arc::clone(waiting),
            terminal: terminal.to_owned(),
            seq: Arc::clone(&seq),
            reply,
        };
        let (waiting, terminal) = (Arc::clone(waiting), terminal.to_owned());
        let claim: OnSeq = Box::new(move |number| {
            let mut table = lock(&waiting);
            // The request may have gone meanwhile.
            if !answer.is_closed() && seq.set(number).is_ok() {
                table.insert((terminal, number), answer);
            }
        });
        (slot, claim)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // Closed first, so a claim after this one's lock adds nothing.
        self.reply.close();
        let mut table = lock(&self.waiting);
        if let Some(&seq) = self.seq.get() {
            table.remove(&(std::mem::take(&mut self.terminal), seq));
        }
    }
}

/// The endpoint of one daemon.
pub struct Hooks {
    sink: Arc<dyn HookSink>,
    /// New at each start, in memory only: a child gets the HMAC of its own terminal.
    tokens: Tokens,
    decision_timeout: Duration,
    waiting: Arc<Waiting>,
    appends: Spawner,
}

impl Hooks {
    /// `appends` runs the appends, which go on when their request hung up and end with the
    /// session's journal: the sessions' spawner, not one stopped before the sessions close.
    pub fn new(
        sink: Arc<dyn HookSink>,
        decision_timeout: Duration,
        appends: Spawner,
    ) -> io::Result<Self> {
        Ok(Self {
            sink,
            tokens: Tokens::random(SECRET_BYTES)?,
            decision_timeout,
            waiting: Arc::default(),
            appends,
        })
    }

    /// The bearer of `terminal`'s hooks, and of no other terminal's.
    pub fn token_for(&self, terminal: &str) -> String {
        self.tokens.token_for(terminal)
    }

    /// Hands the desktop's answer to the hook that waits for it, if one still does.
    pub fn reply(&self, session: &str, seq: u64, body: Vec<u8>) {
        if let Some(answer) = lock(&self.waiting).remove(&(session.to_owned(), seq)) {
            drop(answer.send(body));
        }
    }

    /// Serves `listener` until `stop`, which also cuts the open connections.
    pub async fn serve(self: Arc<Self>, listener: UnixListener, stop: CancellationToken) {
        let listener = Arc::new(listener);
        let accept = move || {
            let listener = Arc::clone(&listener);
            async move { listener.accept().await.map(|(stream, _)| stream) }
        };
        serve_connections(accept, stop.clone(), |stream| {
            let connection = Arc::clone(&self).connection(stream, stop.clone());
            async move {
                // One request's panic must not end the endpoint.
                if AssertUnwindSafe(connection).catch_unwind().await.is_err() {
                    tracing::error!("hook request panicked");
                }
            }
        })
        .await;
    }

    async fn connection(self: Arc<Self>, stream: UnixStream, stop: CancellationToken) {
        let service = service_fn(move |request| {
            let hooks = Arc::clone(&self);
            async move { Ok::<_, Infallible>(hooks.answer(request).await) }
        });
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(HEADER_LIMIT)
            .serve_connection(TokioIo::new(stream), service);
        tokio::select! {
            () = stop.cancelled() => {}
            served = connection => {
                if served.is_err() {
                    tracing::debug!("hook connection broke");
                }
            }
        }
    }

    async fn answer(&self, request: Request<Incoming>) -> Response<Full<Bytes>> {
        if request.uri().path() != "/hook" {
            return status(StatusCode::NOT_FOUND);
        }
        if request.method() != Method::POST {
            return status(StatusCode::METHOD_NOT_ALLOWED);
        }
        let header = |name: &str| {
            request
                .headers()
                .get(HeaderName::from_bytes(name.as_bytes()).ok()?)
                .and_then(|value| value.to_str().ok())
        };
        let Some(terminal) = header(TERMINAL_HEADER).filter(|id| !id.is_empty()) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let terminal = terminal.to_owned();
        let bearer = request
            .headers()
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));
        // Before the body is read and before the terminal is looked up.
        if !bearer.is_some_and(|token| self.tokens.valid_for(&terminal, token)) {
            return status(StatusCode::UNAUTHORIZED);
        }
        let wait = header(TIMEOUT_HEADER)
            .and_then(|value| value.parse().ok())
            .filter(|seconds| *seconds > 0)
            .map_or(self.decision_timeout, Duration::from_secs)
            .min(MAX_DECISION_WAIT);
        let body = match Limited::new(request.into_body(), MAX_REQUEST)
            .collect()
            .await
        {
            Ok(body) => body.to_bytes().to_vec(),
            Err(error) if error.is::<LengthLimitError>() => {
                return status(StatusCode::PAYLOAD_TOO_LARGE);
            }
            Err(_) => return status(StatusCode::BAD_REQUEST),
        };
        self.journal(terminal, body, wait).await
    }

    async fn journal(
        &self,
        terminal: String,
        mut body: Vec<u8>,
        wait: Duration,
    ) -> Response<Full<Bytes>> {
        let Some(event) = event_name(&body) else {
            return status(StatusCode::BAD_REQUEST);
        };
        let decision = is_decision_event(&event);
        if !self.sink.exists(&terminal) {
            return status(StatusCode::NOT_FOUND);
        }
        if body.len() > MAX_HOOK_BODY {
            match slim(&body, decision) {
                Some(slimmed) => body = slimmed,
                None if decision => return fallback(),
                None => return status(StatusCode::PAYLOAD_TOO_LARGE),
            }
        }
        tracing::debug!(session = %terminal, decision, "hook received");
        let (slot, claim) = if decision {
            let (slot, claim) = Slot::new(&self.waiting, &terminal);
            (Some(slot), Some(claim))
        } else {
            (None, None)
        };
        if let Err(error) = self.append(terminal, body, claim).await {
            return status(match error {
                HookError::NoSession => StatusCode::NOT_FOUND,
                HookError::Exited => StatusCode::GONE,
                HookError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                HookError::Journal => StatusCode::INTERNAL_SERVER_ERROR,
            });
        }
        let Some(mut slot) = slot else {
            return status(StatusCode::OK);
        };
        match tokio::time::timeout(wait, &mut slot.reply).await {
            Ok(Ok(reply)) => json(reply.into()),
            _ => fallback(),
        }
    }

    async fn append(
        &self,
        terminal: String,
        body: Vec<u8>,
        claim: Option<OnSeq>,
    ) -> Result<u64, HookError> {
        let sink = Arc::clone(&self.sink);
        let (done, appended) = oneshot::channel();
        self.appends.spawn(async move {
            drop(done.send(sink.append_hook(&terminal, body, claim).await));
        });
        appended.await.unwrap_or(Err(HookError::Journal))
    }
}

fn status(code: StatusCode) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::default());
    *response.status_mut() = code;
    response
}

fn json(body: Bytes) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(body));
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

fn fallback() -> Response<Full<Bytes>> {
    json(Bytes::from_static(FALLBACK_BODY))
}

/// Cuts a body to [`KEPT`], plus `tool_input` for a decision, which the desktop shows, and each
/// background task to id, type and status. `None` when it is no object or stays too large.
fn slim(body: &[u8], decision: bool) -> Option<Vec<u8>> {
    let mut all: BTreeMap<String, Value> = serde_json::from_slice(body).ok()?;
    let mut kept: BTreeMap<&str, Value> = KEPT
        .into_iter()
        .chain(decision.then_some("tool_input"))
        .filter_map(|key| Some((key, all.remove(key)?)))
        .collect();
    if let Some(Value::Array(tasks)) = kept.get_mut("background_tasks")
        && tasks.iter().all(|task| task.is_object() || task.is_null())
    {
        for task in tasks {
            let short = ["id", "type", "status"]
                .map(|key| (key.to_owned(), task.get(key).cloned().unwrap_or_default()));
            *task = Value::Object(short.into_iter().collect());
        }
    }
    kept.insert("kira_slimmed", Value::Bool(true));
    let slimmed = serde_json::to_vec(&kept).ok()?;
    (slimmed.len() <= MAX_HOOK_BODY).then_some(slimmed)
}
