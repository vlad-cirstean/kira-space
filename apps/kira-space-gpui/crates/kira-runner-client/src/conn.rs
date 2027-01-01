//! One handshaken, multiplexed link to a daemon. It dies with its link and is never reused:
//! reconnecting means a new `Conn`.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use futures_util::stream::FuturesUnordered;
use kira_base::sync::lock;
use kira_runner_proto::message::{self, Message};
use kira_runner_proto::mux::{self, Stream};
use kira_runner_proto::transport::Transport;
use kira_runner_proto::{
    CURRENT_PROTO, Driver, ProtoError, client_handshake, encode_frame, read_frame, write_frame,
};
use tokio::io::{AsyncWriteExt as _, BufReader, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::error::{DialError, Error};
use crate::session::AttachStream;

/// Control frames that may wait for the link.
const QUEUE: usize = 64;
/// How long a closing link has for the frames already accepted.
const DRAIN: Duration = Duration::from_secs(2);

/// A stream the runner opened to this desktop. Its first frame is already read.
pub type PeerStream = Stream;

/// Told the errors of requests without an id.
pub type OnAsyncError = dyn Fn(&message::Error) + Send + Sync;

/// Serves one stream the runner opened. The token fires when the link ends, and the future must
/// then end; the stream closes when it is dropped.
pub type PeerHandler =
    dyn Fn(Message, PeerStream, CancellationToken) -> BoxFuture<'static, ()> + Send + Sync;

/// Settings of the handshake and of what arrives unasked.
#[derive(Clone, Default)]
pub struct Options {
    pub kira_version: String,
    /// 0 is the current one.
    pub proto: u64,
    /// 0 is the current one.
    pub min_proto: u64,
    /// Errors of requests without an id: input, resize, signal, ack and hook reply.
    pub on_async_error: Option<Arc<OnAsyncError>>,
    /// Makes this link the desktop: the runner may open streams to it.
    pub on_peer_stream: Option<Arc<PeerHandler>>,
}

struct Waiting {
    last: u64,
    replies: HashMap<u64, oneshot::Sender<Message>>,
}

struct Shared {
    mux: mux::Session,
    info: message::HelloAck,
    waiting: Mutex<Waiting>,
    frames: mpsc::Sender<Vec<u8>>,
    /// Fired by the first failure or by a close.
    done: CancellationToken,
    /// Names this link in every `Attach`; set before any session attaches.
    owner: OnceLock<(String, u64)>,
}

impl Shared {
    fn fail(&self) {
        // The writer still sends what was accepted, then closes the multiplexer.
        self.done.cancel();
        lock(&self.waiting).replies.clear();
    }
}

/// Fails the link when the last handle is gone.
struct Handle(Arc<Shared>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.fail();
    }
}

struct FailOnDrop(Arc<Shared>);

impl Drop for FailOnDrop {
    fn drop(&mut self) {
        self.0.fail();
        self.0.mux.close();
    }
}

/// A live link. Cloning shares it; dropping the last clone closes it.
#[derive(Clone)]
pub struct Conn(Arc<Handle>);

/// Drives `work` and the link under it together, and gives `work`'s result once both ended. `work`
/// must close or drop its [`Conn`].
pub async fn drive<T>(driver: Driver, work: impl Future<Output = T>) -> T {
    let (out, ()) = tokio::join!(work, driver);
    out
}

impl Conn {
    /// Dials, shakes hands and opens the control stream. The returned [`Driver`] moves every byte
    /// and must run until it ends; it ends by itself after [`Conn::close`].
    pub async fn dial(
        cancel: &CancellationToken,
        transport: &dyn Transport,
        options: Options,
    ) -> Result<(Conn, Driver), DialError> {
        let dialed = transport
            .dial(cancel)
            .await
            .map_err(|error| match cancel.is_cancelled() {
                true => DialError::Cancelled,
                false => DialError::Dial {
                    name: transport.name().to_owned(),
                    error,
                },
            })?;
        let mut under = dialed.driver;
        let mut under_done = false;
        let current = |proto: u64| match proto {
            0 => CURRENT_PROTO,
            set => set,
        };
        let hello = message::Hello {
            proto: current(options.proto),
            min_proto: current(options.min_proto),
            kira_version: options.kira_version.clone(),
            ..message::Hello::default()
        };
        let shaken = {
            let shake = client_handshake(dialed.link, hello);
            tokio::pin!(shake);
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => break Err(DialError::Cancelled),
                    done = &mut shake => break done.map_err(DialError::Handshake),
                    () = &mut under, if !under_done => under_done = true,
                }
            }
        };
        let (info, link) = match shaken {
            Ok(shaken) => shaken,
            Err(error) => {
                if !under_done {
                    under.await;
                }
                return Err(error);
            }
        };
        let (mux, mux_driver) = mux::Session::client(link, mux::Config::default());
        let control = match mux::open_control(&mux) {
            Ok(control) => control,
            Err(error) => {
                mux.close();
                mux_driver.await;
                if !under_done {
                    under.await;
                }
                return Err(DialError::Mux(error));
            }
        };
        let (frames, queued) = mpsc::channel(QUEUE);
        let shared = Arc::new(Shared {
            mux,
            info,
            waiting: Mutex::new(Waiting {
                last: 0,
                replies: HashMap::new(),
            }),
            frames,
            done: CancellationToken::new(),
            owner: OnceLock::new(),
        });
        let (read, write) = tokio::io::split(control);
        let guard = FailOnDrop(shared.clone());
        let parts = (shared.clone(), shared.clone(), shared.clone());
        let on_async = options.on_async_error.clone();
        let peer = options.on_peer_stream.clone();
        let serves = peer.is_some();
        let mut driver: Driver = Box::pin(async move {
            let _guard = guard;
            let (reading, writing, accepting) = parts;
            tokio::join!(
                async {
                    if !under_done {
                        under.await;
                    }
                },
                mux_driver,
                read_control(reading, read, on_async),
                write_control(writing, write, queued),
                accept_peers(accepting, peer),
            );
        });
        let conn = Conn(Arc::new(Handle(shared)));
        if serves {
            let mut ended = false;
            let served = tokio::select! {
                biased;
                () = cancel.cancelled() => Err(DialError::Cancelled),
                reply = conn.call(|req| {
                    message::Serve {
                        req,
                        role: message::ROLE_DESKTOP.to_owned(),
                        ..message::Serve::default()
                    }
                    .into()
                }) => reply.map(drop).map_err(|error| DialError::Serve(Box::new(error))),
                () = &mut driver => {
                    ended = true;
                    Err(DialError::Serve(Box::new(Error::LinkLost)))
                }
            };
            if let Err(error) = served {
                drop(conn);
                // A completed driver is not polled again.
                if !ended {
                    driver.await;
                }
                return Err(error);
            }
        }
        Ok((conn, driver))
    }

    /// The runner's answer to the handshake: its version and host.
    pub fn info(&self) -> &message::HelloAck {
        &self.shared().info
    }

    /// Resolves once the link is gone or closing.
    pub async fn done(&self) {
        self.shared().done.cancelled().await;
    }

    pub fn is_done(&self) -> bool {
        self.shared().done.is_cancelled()
    }

    /// Ends the link. Agents stay in the daemon. The driver then ends by itself.
    pub fn close(&self) {
        self.shared().fail();
    }

    fn shared(&self) -> &Shared {
        &self.0.0
    }

    pub(crate) fn set_owner(&self, owner: &str, link_gen: u64) {
        // Set once, before any session attaches on this link.
        self.shared().owner.set((owner.to_owned(), link_gen)).ok();
    }

    /// Writes a message that has no reply. A refusal arrives through
    /// [`Options::on_async_error`].
    pub async fn send(&self, message: Message) -> Result<(), Error> {
        let shared = self.shared();
        if shared.done.is_cancelled() {
            return Err(Error::LinkLost);
        }
        let frame = encode_frame(&message).map_err(Error::proto)?;
        shared.frames.send(frame).await.map_err(|_| Error::LinkLost)
    }

    /// Sends the request `build` makes for a fresh id and waits for its reply. Dropping the
    /// future forgets the request.
    async fn call(&self, build: impl FnOnce(u64) -> Message) -> Result<Message, Error> {
        let shared = self.shared();
        let (answer, reply) = oneshot::channel();
        let req = {
            let mut waiting = lock(&shared.waiting);
            if shared.done.is_cancelled() {
                return Err(Error::LinkLost);
            }
            waiting.last += 1;
            let req = waiting.last;
            waiting.replies.insert(req, answer);
            req
        };
        let _forget = Forget(shared, req);
        self.send(build(req)).await?;
        match reply.await {
            Ok(Message::Error(error)) => Err(Error::Runner(error)),
            Ok(message) => Ok(message),
            Err(_) => Err(Error::LinkLost),
        }
    }

    /// Spawns a session. It is idempotent on the session id, so a retry never starts a second
    /// agent.
    pub async fn start(&self, spec: message::SpawnSpec) -> Result<message::Spawned, Error> {
        match self
            .call(|req| message::Spawn::new(req, spec).into())
            .await?
        {
            Message::Spawned(spawned) => Ok(spawned),
            _ => Err(Error::Unexpected("spawn")),
        }
    }

    /// Every session the runner holds.
    pub async fn list(&self) -> Result<Vec<message::SessionInfo>, Error> {
        let build = |req| {
            message::List {
                req,
                ..message::List::default()
            }
            .into()
        };
        match self.call(build).await? {
            Message::SessionList(list) => Ok(list.sessions),
            _ => Err(Error::Unexpected("list")),
        }
    }

    /// Where the agent of `terminal` reaches the daemon's hook endpoint.
    pub async fn hook_env(&self, terminal: &str) -> Result<message::HookEnvReply, Error> {
        let build = |req| {
            message::HookEnv {
                req,
                terminal: terminal.to_owned(),
                ..message::HookEnv::default()
            }
            .into()
        };
        match self.call(build).await? {
            Message::HookEnvReply(reply) => Ok(reply),
            _ => Err(Error::Unexpected("hook")),
        }
    }

    /// Where agents reach the daemon's MCP proxy.
    pub async fn mcp_env(&self) -> Result<message::McpEnvReply, Error> {
        let build = |req| {
            message::McpEnv {
                req,
                ..message::McpEnv::default()
            }
            .into()
        };
        match self.call(build).await? {
            Message::McpEnvReply(reply) => Ok(reply),
            _ => Err(Error::Unexpected("mcp")),
        }
    }

    /// Deletes an exited session and its journal on the runner.
    pub async fn forget(&self, session: &str) -> Result<(), Error> {
        let build = |req| {
            message::Forget {
                req,
                session: session.to_owned(),
                ..message::Forget::default()
            }
            .into()
        };
        match self.call(build).await? {
            Message::Forgotten(_) => Ok(()),
            _ => Err(Error::Unexpected("forget")),
        }
    }

    /// The daemon's task, descriptor and session counts, when it runs with debugging on.
    pub async fn debug(&self) -> Result<message::DebugInfo, Error> {
        let build = |req| {
            message::Debug {
                req,
                ..message::Debug::default()
            }
            .into()
        };
        match self.call(build).await? {
            Message::DebugInfo(info) => Ok(info),
            _ => Err(Error::Unexpected("debug")),
        }
    }

    /// Ends every running session and gives their ids; a zero `grace` is the daemon's default.
    /// With `exit` the daemon closes after the answer. It has a stream of its own, so a stop of
    /// several seconds never holds the control stream.
    pub async fn stop_all(&self, grace: Duration, exit: bool) -> Result<Vec<String>, Error> {
        let stop = message::StopAll {
            req: 1,
            grace_ms: u32::try_from(grace.as_millis()).unwrap_or(u32::MAX),
            exit,
            ..message::StopAll::default()
        };
        match self.round_trip(stop.into()).await? {
            Message::StoppedAll(done) => Ok(done.sessions),
            _ => Err(Error::Unexpected("stop all")),
        }
    }

    /// A stream of the session's records from `from_seq`. A second attach supersedes the first.
    pub(crate) async fn attach(&self, session: &str, from_seq: u64) -> Result<AttachStream, Error> {
        let (owner, link_gen) = self.shared().owner.get().cloned().unwrap_or_default();
        let attach = message::Attach {
            session: session.to_owned(),
            from_seq,
            owner,
            link_gen,
            ..message::Attach::default()
        };
        Ok(AttachStream::new(self.open_with(attach.into()).await?))
    }

    /// A new stream. A session that cannot open one is dead.
    fn open(&self) -> Result<Stream, Error> {
        self.shared().mux.open().map_err(|_| {
            self.close();
            Error::LinkLost
        })
    }

    /// A new stream whose first frame is `first`.
    pub(crate) async fn open_with(&self, first: Message) -> Result<Stream, Error> {
        if self.is_done() {
            return Err(Error::LinkLost);
        }
        let mut stream = self.open()?;
        write_frame(&mut stream, &first)
            .await
            .map_err(|error| match error {
                ProtoError::TooLarge | ProtoError::Malformed(_) => Error::proto(error),
                _ => Error::LinkLost,
            })?;
        Ok(stream)
    }

    /// One request on a fresh stream and its one reply, so a slow file op never holds up the
    /// control stream. A runner `Error` is the error.
    pub(crate) async fn round_trip(&self, request: Message) -> Result<Message, Error> {
        let mut stream = self.open_with(request).await?;
        next_message(&mut stream).await
    }
}

/// The next frame of a known type. A runner `Error` is the error, and an ended stream is a lost
/// link. Not cancel safe: dropping the future may leave half a frame behind.
pub(crate) async fn next_message<R>(from: &mut R) -> Result<Message, Error>
where
    R: tokio::io::AsyncRead + Unpin + ?Sized,
{
    loop {
        match read_frame(from).await {
            Ok(Message::Error(error)) => return Err(Error::Runner(error)),
            Ok(message) => return Ok(message),
            Err(ProtoError::UnknownType(_)) => {}
            Err(_) => return Err(Error::LinkLost),
        }
    }
}

struct Forget<'a>(&'a Shared, u64);

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        lock(&self.0.waiting).replies.remove(&self.1);
    }
}

fn reply_id(message: &Message) -> Option<u64> {
    Some(match message {
        Message::Error(m) => m.req,
        Message::Spawned(m) => m.req,
        Message::SessionList(m) => m.req,
        Message::HookEnvReply(m) => m.req,
        Message::McpEnvReply(m) => m.req,
        Message::Forgotten(m) => m.req,
        Message::DebugInfo(m) => m.req,
        Message::Served(m) => m.req,
        _ => return None,
    })
}

/// Routes control replies to their callers. One future for the life of the link: a frame read is
/// never dropped half way.
async fn read_control(
    shared: Arc<Shared>,
    read: ReadHalf<Stream>,
    on_async: Option<Arc<OnAsyncError>>,
) {
    let mut read = BufReader::new(read);
    loop {
        let message = match read_frame(&mut read).await {
            Ok(message) => message,
            Err(ProtoError::UnknownType(_)) => continue,
            Err(_) => break,
        };
        let Some(req) = reply_id(&message) else {
            continue;
        };
        let waiter = lock(&shared.waiting).replies.remove(&req);
        match (waiter, message) {
            // The caller may have given up.
            (Some(waiter), message) => {
                waiter.send(message).ok();
            }
            (None, Message::Error(error)) if req == 0 => {
                tracing::warn!(scope = "runner", code = %error.code, "request refused");
                if let Some(on_async) = &on_async {
                    on_async(&error);
                }
            }
            (None, _) => {}
        }
    }
    shared.fail();
}

/// The one writer of the control stream, so a cancelled caller never leaves half a frame. Closes
/// the multiplexer once the link is done and the accepted frames are out.
async fn write_control(
    shared: Arc<Shared>,
    mut write: WriteHalf<Stream>,
    mut queued: mpsc::Receiver<Vec<u8>>,
) {
    let writing = async {
        loop {
            let frame = tokio::select! {
                biased;
                frame = queued.recv() => frame,
                () = shared.done.cancelled() => queued.try_recv().ok(),
            };
            let Some(frame) = frame else { break };
            let written = async {
                write.write_all(&frame).await?;
                write.flush().await
            };
            if written.await.is_err() {
                shared.fail();
                break;
            }
        }
    };
    let overdue = async {
        shared.done.cancelled().await;
        sleep(DRAIN).await;
    };
    tokio::select! {
        () = writing => {}
        () = overdue => {}
    }
    shared.mux.close();
}

/// Serves the streams the runner opens, all in this one future.
async fn accept_peers(shared: Arc<Shared>, handler: Option<Arc<PeerHandler>>) {
    let Some(handler) = handler else { return };
    let cancel = CancellationToken::new();
    let mut serving = FuturesUnordered::new();
    loop {
        tokio::select! {
            () = shared.done.cancelled() => break,
            accepted = shared.mux.accept() => match accepted {
                Ok(stream) => serving.push(serve_peer(stream, handler.clone(), cancel.clone())),
                Err(_) => break,
            },
            Some(()) = serving.next(), if !serving.is_empty() => {}
        }
    }
    cancel.cancel();
    while serving.next().await.is_some() {}
}

async fn serve_peer(mut stream: Stream, handler: Arc<PeerHandler>, cancel: CancellationToken) {
    let first = tokio::select! {
        () = cancel.cancelled() => return,
        first = read_frame(&mut stream) => first,
    };
    if let Ok(first) = first {
        handler(first, stream, cancel).await;
    }
}
