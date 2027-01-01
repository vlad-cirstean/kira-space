//! One runner session the client keeps attached. Records reach its handler once each, in sequence
//! order, across link drops and client restarts.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_runner_proto::message::{self, Message, Record};
use kira_runner_proto::mux::Stream;
use kira_runner_proto::write_frame;
use tokio::io::{BufReader, ReadHalf, WriteHalf};
use tokio_util::sync::CancellationToken;

use crate::client::Shared;
use crate::conn::{Conn, next_message};
use crate::error::{BoxError, Error};

/// How many applied records may pass without an ack while the stream keeps delivering.
const ACK_EVERY: u32 = 64;

/// Sits between frame decode and dispatch on every attach stream: it gets each `Record` and
/// `Detached` and returns what the session then applies. The fault suite reorders and repeats.
pub type Intercept = dyn Fn(Message) -> Vec<Message> + Send + Sync;

/// Persists the highest sequence number applied per session.
pub trait SeqStore: Send + Sync {
    /// 0 for a session never seen.
    fn last_seq<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<u64, BoxError>>;

    fn set_last_seq<'a>(
        &'a self,
        session: &'a str,
        seq: u64,
    ) -> BoxFuture<'a, Result<(), BoxError>>;
}

/// Applies a session's records. A handler that waits holds its own session only; blocking work
/// inside the returned future holds every session of the client, so send it elsewhere.
pub trait Handler: Send + Sync {
    /// Called in sequence order, never twice for one number, and finished before the next record
    /// is read. An error ends the session without persisting or acking the record.
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>>;

    /// Takes the records already applied before a restart, for [`crate::Client::open_repaint`].
    /// They never reach `apply` and never move the cursor.
    fn repaint<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        let _ = record;
        Box::pin(std::future::ready(Ok(())))
    }
}

/// One session's record stream.
pub(crate) struct AttachStream {
    read: BufReader<ReadHalf<Stream>>,
    write: WriteHalf<Stream>,
}

impl AttachStream {
    pub(crate) fn new(stream: Stream) -> Self {
        let (read, write) = tokio::io::split(stream);
        Self {
            read: BufReader::new(read),
            write,
        }
    }

    /// The next `Record`, or the final `Detached`. Not cancel safe.
    async fn next(&mut self) -> Result<Message, Error> {
        loop {
            let message = next_message(&mut self.read).await?;
            if matches!(message, Message::Record(_) | Message::Detached(_)) {
                return Ok(message);
            }
        }
    }

    /// Whether more is read already: if not, the next read may wait.
    fn has_buffered(&self) -> bool {
        !self.read.buffer().is_empty()
    }

    /// A failed write means the link is dying; the next attach resumes.
    async fn ack(&mut self, session: &str, seq: u64) {
        let ack = message::Ack {
            session: session.to_owned(),
            seq,
            ..message::Ack::default()
        };
        write_frame(&mut self.write, &ack.into()).await.ok();
    }
}

pub(crate) struct State {
    pub(crate) id: String,
    handler: Arc<dyn Handler>,
    progress: Mutex<Progress>,
    /// Fired once the session ended.
    ended: CancellationToken,
}

struct Progress {
    last: u64,
    /// The first attach starts at 1 and repaints what was applied before.
    repaint: bool,
    error: Option<Error>,
}

impl State {
    pub(crate) fn new(id: &str, handler: Arc<dyn Handler>, last: u64, repaint: bool) -> Arc<Self> {
        Arc::new(Self {
            id: id.to_owned(),
            handler,
            progress: Mutex::new(Progress {
                last,
                repaint: repaint && last > 0,
                error: None,
            }),
            ended: CancellationToken::new(),
        })
    }

    /// Ends the session once. The caller then removes it from its client.
    pub(crate) fn finish(&self, error: Option<Error>) {
        let mut progress = lock(&self.progress);
        if !self.ended.is_cancelled() {
            progress.error = error;
            self.ended.cancel();
        }
    }

    fn last(&self) -> u64 {
        lock(&self.progress).last
    }
}

/// A handle on an open session. Dropping it leaves the session running.
pub struct Session {
    pub(crate) state: Arc<State>,
    pub(crate) shared: Arc<Shared>,
}

impl Session {
    pub fn id(&self) -> &str {
        &self.state.id
    }

    /// The highest sequence number applied and persisted.
    pub fn last(&self) -> u64 {
        self.state.last()
    }

    /// Resolves when the session ended: exit applied, superseded, failed or closed.
    pub async fn done(&self) {
        self.state.ended.cancelled().await;
    }

    pub fn is_done(&self) -> bool {
        self.state.ended.is_cancelled()
    }

    /// Why the session ended; `None` while running and after a clean exit.
    pub fn error(&self) -> Option<Error> {
        lock(&self.state.progress).error.clone()
    }

    /// Stops applying records and detaches. The agent keeps running.
    pub fn close(&self) {
        self.shared.end(&self.state, Some(Error::Closed));
    }

    /// Deletes the exited session on the runner.
    pub async fn forget(&self) -> Result<(), Error> {
        self.shared.forget(self.id()).await
    }

    /// Writes to the agent's terminal or stdin. Fails at once while the link is down.
    pub async fn input(&self, data: Vec<u8>) -> Result<(), Error> {
        self.send_input(data, false).await
    }

    /// Closes a pipe session's stdin.
    pub async fn close_input(&self) -> Result<(), Error> {
        self.send_input(Vec::new(), true).await
    }

    async fn send_input(&self, data: Vec<u8>, eof: bool) -> Result<(), Error> {
        let input = message::Input {
            session: self.id().to_owned(),
            data,
            eof,
            ..message::Input::default()
        };
        self.shared.send(input.into()).await
    }

    /// Sets a PTY session's window size.
    pub async fn resize(&self, cols: u16, rows: u16) -> Result<(), Error> {
        let resize = message::Resize {
            session: self.id().to_owned(),
            cols,
            rows,
            ..message::Resize::default()
        };
        self.shared.send(resize.into()).await
    }

    /// Sends `signal` to the session's process group.
    pub async fn signal(&self, signal: i64) -> Result<(), Error> {
        self.shared.signal(self.id(), signal).await
    }

    /// Answers a decision hook record. A reply lost to a drop is not retried: the daemon denies
    /// at its time limit.
    pub async fn hook_reply(&self, seq: u64, body: Vec<u8>) -> Result<(), Error> {
        let reply = message::HookReply {
            session: self.id().to_owned(),
            seq,
            body,
            ..message::HookReply::default()
        };
        self.shared.send(reply.into()).await
    }
}

/// Attaches on `conn` and applies records until the stream ends. A dead link just returns; the
/// client starts a new pump on the next one.
pub(crate) async fn pump(shared: Arc<Shared>, state: Arc<State>, conn: Conn) {
    let (from, repaint) = {
        let progress = lock(&state.progress);
        match progress.repaint {
            true => (1, true),
            false => (progress.last + 1, false),
        }
    };
    if state.ended.is_cancelled() {
        return;
    }
    let Ok(mut stream) = conn.attach(&state.id, from).await else {
        return;
    };
    // A drop in the middle of a replay resumes from `last + 1` and never repaints twice.
    lock(&state.progress).repaint = false;
    let mut since_ack = 0;
    loop {
        // The read is dropped only together with its stream.
        let next = tokio::select! {
            biased;
            () = state.ended.cancelled() => return,
            next = stream.next() => next,
        };
        let message = match next {
            Ok(message) => message,
            Err(error @ Error::Runner(_)) => {
                // The runner no longer has the session.
                shared.end(&state, Some(error));
                return;
            }
            Err(_) => return,
        };
        let messages = match shared.intercept() {
            Some(intercept) => intercept(message),
            None => vec![message],
        };
        for message in messages {
            match message {
                Message::Record(record) => {
                    if let Err(error) = apply(
                        &shared,
                        &state,
                        &mut stream,
                        &record,
                        &mut since_ack,
                        repaint,
                    )
                    .await
                    {
                        shared.end(&state, Some(error));
                        return;
                    }
                }
                Message::Detached(detached) => {
                    let error = match detached.reason.as_str() {
                        message::DETACH_EXITED => {
                            stream.ack(&state.id, state.last()).await;
                            None
                        }
                        message::DETACH_SUPERSEDED => Some(Error::Superseded),
                        message::DETACH_AHEAD => Some(Error::Ahead),
                        _ => Some(Error::Detached(detached.reason)),
                    };
                    shared.end(&state, error);
                    return;
                }
                _ => {}
            }
        }
    }
}

/// One record through dedupe, handler, store and ack, in that order.
async fn apply(
    shared: &Shared,
    state: &State,
    stream: &mut AttachStream,
    record: &Record,
    since_ack: &mut u32,
    repaint: bool,
) -> Result<(), Error> {
    let seq = record.seq;
    if seq <= state.last() {
        if repaint {
            state
                .handler
                .repaint(record)
                .await
                .map_err(|error| Error::Repaint {
                    seq,
                    error: Arc::new(error),
                })?;
        }
        return Ok(()); // replayed after a reattach
    }
    state
        .handler
        .apply(record)
        .await
        .map_err(|error| Error::Apply {
            seq,
            error: Arc::new(error),
        })?;
    shared
        .store()
        .set_last_seq(&state.id, seq)
        .await
        .map_err(|error| Error::Persist {
            seq,
            error: Arc::new(error),
        })?;
    lock(&state.progress).last = seq;
    *since_ack += 1;
    if !stream.has_buffered() || *since_ack >= ACK_EVERY {
        *since_ack = 0;
        stream.ack(&state.id, seq).await;
    }
    Ok(())
}
