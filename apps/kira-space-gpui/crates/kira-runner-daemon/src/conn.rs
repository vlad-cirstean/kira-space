//! One client link: peer check, handshake, then a handler per stream. Every handler ends when
//! the link does.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_process::Signal;
use kira_process::socket::serve_connections;
use kira_runner_proto::message::{
    Attach, CODE_BAD_REQUEST, CODE_CONFLICT, CODE_EXITED, CODE_INTERNAL, CODE_NO_SESSION,
    CODE_UNSUPPORTED, DebugInfo, Error as Refusal, Forgotten, HookEnvReply, McpEnvReply, Message,
    ROLE_DESKTOP, Served, SessionList, Spawned,
};
use kira_runner_proto::mux::{Config as MuxConfig, Session as Mux, Stream};
use kira_runner_proto::{
    CURRENT_PROTO, ProtoError, ServerInfo, read_frame, server_handshake, write_frame,
};
use tokio::io::ReadHalf;
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;

use crate::attach::AttachError;
use crate::desk::Claim;
use crate::error::Error;
use crate::files::Uploads;
use crate::server::Shared;
use crate::session::Session;
use crate::{git, pack, runtime, stop, watch};

/// The highest signal number a client may send.
const MAX_SIGNAL: i64 = 64;

/// The state of one authenticated link.
struct Link {
    shared: Arc<Shared>,
    /// Cancelled when the link is gone or the daemon stops serving.
    gone: CancellationToken,
    mux: Arc<Mux>,
    /// Session id to the newest attach of it on this link.
    attached: Mutex<HashMap<String, (u64, CancellationToken)>>,
    attaches: Mutex<u64>,
    /// Chunked file writes this link has open; dropped with it.
    files: Arc<Uploads>,
    desk: Mutex<Option<Claim>>,
}

/// Counts the link as a client for as long as it lives.
struct Client(Arc<Shared>);

impl Client {
    fn new(shared: &Arc<Shared>) -> Self {
        shared.clients.fetch_add(1, Ordering::Relaxed);
        Self(Arc::clone(shared))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::Relaxed);
        self.0.touch();
    }
}

pub(crate) async fn serve(shared: Arc<Shared>, stream: UnixStream) {
    // Before one byte is read.
    let uid = match stream.peer_cred() {
        Ok(peer) => peer.uid(),
        Err(error) => {
            tracing::warn!(error = %error.kind(), "peer credentials unreadable, refused");
            return;
        }
    };
    if !(shared.config.peer_allowed)(uid) {
        tracing::warn!(uid, "peer uid refused");
        return;
    }
    let _client = Client::new(&shared);
    let info = ServerInfo {
        proto: CURRENT_PROTO,
        runner_version: shared.config.version.clone(),
        host: shared.config.host.clone(),
    };
    let stopping = shared.serving.token().clone();
    let greeted = tokio::select! {
        () = stopping.cancelled() => return,
        greeted = server_handshake(stream, &info) => greeted,
    };
    let stream = match greeted {
        Ok((_, stream)) => stream,
        Err(error) => {
            // The error's text may quote the peer.
            tracing::info!(
                rejected = matches!(error, kira_runner_proto::HandshakeError::Rejected { .. }),
                "handshake failed"
            );
            return;
        }
    };
    let (mux, driver) = Mux::server(stream, MuxConfig::default());
    let link = Arc::new(Link {
        gone: CancellationToken::new(),
        mux: Arc::new(mux),
        attached: Mutex::default(),
        attaches: Mutex::default(),
        files: Arc::default(),
        desk: Mutex::default(),
        shared,
    });
    let closer = async {
        tokio::select! {
            () = stopping.cancelled() => {
                // A handler stuck on a peer that reads nothing ends with the streams.
                link.mux.close();
                link.gone.cancel();
            }
            () = link.gone.cancelled() => {}
        }
    };
    let streams = async {
        let accept = || {
            let (mux, gone) = (Arc::clone(&link.mux), link.gone.clone());
            async move {
                match mux.accept().await {
                    Ok(stream) => Ok(stream),
                    Err(_) => {
                        gone.cancel();
                        std::future::pending().await
                    }
                }
            }
        };
        serve_connections(accept, link.gone.clone(), |stream| {
            let link = Arc::clone(&link);
            async move {
                // A task each: one stream's replay or file call must not hold back the next.
                let (done, ended) = tokio::sync::oneshot::channel::<()>();
                let serving = link.shared.serving.clone();
                serving.spawn(async move {
                    serve_stream(&link, stream).await;
                    drop(done);
                });
                drop(ended.await);
            }
        })
        .await;
        // The desktop slot is free before the link closes, so no new stream is opened on it.
        lock(&link.desk).take();
        link.mux.close();
    };
    tokio::join!(driver, closer, streams);
}

/// A stream whose first message owns it whole goes to that service; any other is a request and
/// answer stream.
async fn serve_stream(link: &Arc<Link>, mut stream: Stream) {
    let shared = &link.shared;
    let gone = &link.gone;
    loop {
        let read = tokio::select! {
            () = gone.cancelled() => return,
            read = read_frame(&mut stream) => read,
        };
        let message = match read {
            Ok(message) => message,
            Err(error @ ProtoError::UnknownType(_)) => {
                let Some(reply) = error.reply() else { return };
                if write_frame(&mut stream, &reply.into()).await.is_err() {
                    return;
                }
                continue;
            }
            Err(_) => return,
        };
        match message {
            Message::Attach(ask) => return attach(link, stream, ask).await,
            Message::FileWatch(ask) => {
                return watch::serve(stream, ask, &shared.serving, gone).await;
            }
            Message::GitExec(ask) => return git::serve(&mut stream, &ask, &shared.env, gone).await,
            Message::PackStream(ask) => {
                return pack::serve(&mut stream, &ask, &shared.env, gone).await;
            }
            Message::BridgeOpen(ask) => {
                return pack::bridge(&mut stream, &ask, &shared.desk, gone).await;
            }
            Message::RoutedOp(ask) => {
                return shared
                    .ops
                    .serve(&mut stream, ask, &shared.desk, &shared.serving, gone)
                    .await;
            }
            Message::OpStatus(_) => return shared.ops.status(&mut stream).await,
            Message::StopAll(ask) => return stop::all(shared, &mut stream, &ask).await,
            message => {
                let answered = tokio::select! {
                    () = gone.cancelled() => return,
                    answered = control(link, message) => answered,
                };
                if let Some(reply) = answered
                    && write_frame(&mut stream, &reply).await.is_err()
                {
                    return;
                }
            }
        }
    }
}

/// Streams a session's records until the client detaches, the stream closes or a newer attach
/// supersedes it. `Ack` and `Detach` may arrive on the same stream meanwhile.
async fn attach(link: &Arc<Link>, mut stream: Stream, ask: Attach) {
    let Some(session) = link.shared.manager.session(&ask.session) else {
        let reply = refusal(CODE_NO_SESSION, Error::NoSession.to_string(), 0);
        // A peer that is gone needs no answer.
        drop(write_frame(&mut stream, &reply).await);
        return;
    };
    let stop = link.gone.child_token();
    let number = {
        let mut attaches = lock(&link.attaches);
        *attaches += 1;
        *attaches
    };
    lock(&link.attached).insert(ask.session.clone(), (number, stop.clone()));
    let (mut from, mut to) = tokio::io::split(stream);
    let streaming = async {
        let sent = session
            .attach(&mut to, ask.from_seq, &ask.owner, ask.link_gen, &stop)
            .await;
        // Ends the reader.
        stop.cancel();
        sent
    };
    let (sent, ()) = tokio::join!(streaming, listen(&session, &mut from, &stop));
    {
        let mut attached = lock(&link.attached);
        if attached
            .get(&ask.session)
            .is_some_and(|(live, _)| *live == number)
        {
            attached.remove(&ask.session);
        }
    }
    match sent {
        Ok(()) | Err(AttachError::Superseded | AttachError::Stale | AttachError::Cancelled) => {}
        Err(error) => tracing::info!(
            session = %session.id(),
            reason = match error {
                AttachError::Ahead => "ahead",
                AttachError::Journal => "journal",
                _ => "write",
            },
            "attach ended"
        ),
    }
}

async fn listen(session: &Session, from: &mut ReadHalf<Stream>, stop: &CancellationToken) {
    loop {
        let read = tokio::select! {
            () = stop.cancelled() => return,
            read = read_frame(from) => read,
        };
        match read {
            Ok(Message::Ack(ack)) => session.ack(ack.seq),
            Ok(Message::Detach(_)) => break,
            Ok(_) | Err(ProtoError::UnknownType(_)) => {}
            Err(_) => break,
        }
    }
    stop.cancel();
}

fn refusal(code: &str, message: String, req: u64) -> Message {
    Refusal {
        code: code.to_owned(),
        message,
        req,
        ..Refusal::default()
    }
    .into()
}

fn failed(error: &Error, req: u64) -> Message {
    let code = match error {
        Error::NoSession => CODE_NO_SESSION,
        Error::SpecConflict | Error::Running => CODE_CONFLICT,
        Error::BadSpec | Error::BadSession => CODE_BAD_REQUEST,
        Error::Exited => CODE_EXITED,
        _ => CODE_INTERNAL,
    };
    refusal(code, error.to_string(), req)
}

/// Runs `work` on session `id`; an error becomes the answer, success has none.
async fn on_session(
    link: &Link,
    id: &str,
    work: impl AsyncFnOnce(Arc<Session>) -> Result<(), Error>,
) -> Option<Message> {
    let Some(session) = link.shared.manager.session(id) else {
        return Some(failed(&Error::NoSession, 0));
    };
    work(session).await.err().map(|error| failed(&error, 0))
}

/// Answers one request; `None` means no reply.
async fn control(link: &Arc<Link>, message: Message) -> Option<Message> {
    let shared = &link.shared;
    let manager = &shared.manager;
    match message {
        Message::Spawn(ask) => Some(match manager.create(ask.spec()).await {
            Ok((session, created)) => {
                let info = session.info();
                Spawned {
                    req: ask.req,
                    session: info.session,
                    created,
                    last_seq: info.last_seq,
                    pid: info.pid,
                    ..Spawned::default()
                }
                .into()
            }
            Err(error) => failed(&error, ask.req),
        }),
        Message::List(ask) => Some(
            SessionList {
                req: ask.req,
                sessions: manager.list(),
                ..SessionList::default()
            }
            .into(),
        ),
        Message::Input(ask) => {
            on_session(link, &ask.session, async |session| {
                session.queue_input(ask.data, ask.eof)
            })
            .await
        }
        Message::Resize(ask) => {
            on_session(link, &ask.session, async |session| {
                session.resize(ask.cols, ask.rows).await
            })
            .await
        }
        Message::Signal(ask) => {
            let signal = i32::try_from(ask.sig)
                .ok()
                .filter(|_| (1..=MAX_SIGNAL).contains(&ask.sig))
                .and_then(Signal::from_named_raw);
            let Some(signal) = signal else {
                let why = "signal out of range".to_owned();
                return Some(refusal(CODE_BAD_REQUEST, why, 0));
            };
            on_session(link, &ask.session, async |session| session.signal(signal)).await
        }
        Message::Ack(ask) => {
            on_session(link, &ask.session, async |session| {
                session.ack(ask.seq);
                Ok(())
            })
            .await
        }
        Message::Detach(ask) => {
            if let Some((_, stop)) = lock(&link.attached).get(&ask.session) {
                stop.cancel();
            }
            None
        }
        Message::HookReply(ask) => {
            shared.hooks.reply(&ask.session, ask.seq, ask.body);
            None
        }
        Message::Forget(ask) => Some(match manager.remove(&ask.session).await {
            Ok(()) => Forgotten {
                req: ask.req,
                ..Forgotten::default()
            }
            .into(),
            Err(error) => failed(&error, ask.req),
        }),
        Message::Debug(ask) => Some(if shared.config.debug {
            debug_info(shared, ask.req)
        } else {
            let why = "runner: debug disabled".to_owned();
            refusal(CODE_UNSUPPORTED, why, ask.req)
        }),
        Message::Serve(ask) => {
            if ask.role == ROLE_DESKTOP {
                let claim = shared.desk.serve(Arc::clone(&link.mux));
                *lock(&link.desk) = Some(claim);
            }
            Some(
                Served {
                    req: ask.req,
                    ..Served::default()
                }
                .into(),
            )
        }
        Message::HookEnv(ask) => Some(if ask.terminal.is_empty() {
            let why = "runner: hook env needs a terminal".to_owned();
            refusal(CODE_BAD_REQUEST, why, ask.req)
        } else {
            HookEnvReply {
                req: ask.req,
                socket: shared.hooks_sock.clone(),
                token: shared.hooks.token_for(&ask.terminal),
                ..HookEnvReply::default()
            }
            .into()
        }),
        Message::McpEnv(ask) => Some(
            McpEnvReply {
                req: ask.req,
                agent: shared.ports.agent,
                db: shared.ports.db,
                script: shared.ports.script,
                ..McpEnvReply::default()
            }
            .into(),
        ),
        message => file_call(link, message).await,
    }
}

/// A file call, which blocks; any other message has no meaning here.
async fn file_call(link: &Link, message: Message) -> Option<Message> {
    let files = Arc::clone(&link.files);
    let answered = link.shared.serving.blocking(move || files.reply(&message));
    match answered.await {
        Ok(Some(reply)) => Some(reply),
        Ok(None) => {
            let why = "message not valid on a runner stream".to_owned();
            Some(refusal(CODE_UNSUPPORTED, why, 0))
        }
        Err(_) => Some(refusal(CODE_INTERNAL, "runner: file call failed".into(), 0)),
    }
}

fn debug_info(shared: &Shared, req: u64) -> Message {
    let count = |value: usize| i64::try_from(value).unwrap_or(i64::MAX);
    DebugInfo {
        req,
        goroutines: count(runtime::alive()),
        fds: open_fds(),
        sessions: count(shared.manager.list().len()),
        live: count(shared.manager.live()),
        ..DebugInfo::default()
    }
    .into()
}

/// This process's open descriptors, -1 when the system tells none.
fn open_fds() -> i64 {
    ["/proc/self/fd", "/dev/fd"]
        .into_iter()
        .find_map(|dir| std::fs::read_dir(dir).ok())
        .map_or(-1, |entries| entries.count() as i64)
}
