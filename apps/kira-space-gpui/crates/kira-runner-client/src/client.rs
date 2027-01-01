//! Keeps one runner link alive: redials with backoff, reattaches every open session from its last
//! applied sequence number, and drops records it already applied.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use backon::{BackoffBuilder as _, ExponentialBuilder};
use futures_util::StreamExt as _;
use futures_util::stream::FuturesUnordered;
use kira_base::ids::new_id;
use kira_base::sync::lock;
use kira_runner_proto::Driver;
use kira_runner_proto::message::{self, Message};
use kira_runner_proto::transport::Transport;
use tokio::sync::{mpsc, watch};
use tokio::time::sleep;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::conn::{Conn, Options};
use crate::error::{DialError, Error};
use crate::files::Files;
use crate::session::{self, Handler, Intercept, SeqStore, Session, pump};

const FIRST_WAIT: Duration = Duration::from_millis(100);
const MAX_WAIT: Duration = Duration::from_secs(5);
const OFFLINE_AFTER: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// The first dial is in progress.
    #[default]
    Connecting,
    /// Handshaken, sessions attached.
    Connected,
    /// The link was lost and is being dialed again.
    Reconnecting,
    /// Several dials failed in a row; still retrying.
    Offline,
    /// The runner refused this client; no retry.
    Failed,
    Closed,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Reconnecting => "reconnecting",
            Self::Offline => "offline",
            Self::Failed => "failed",
            Self::Closed => "closed",
        })
    }
}

/// Gives the waits between dials, fresh after each link.
pub type Backoff = dyn Fn() -> Box<dyn Iterator<Item = Duration> + Send> + Send + Sync;

/// Told every state change, in order, from the driver. It must not block.
pub type OnState = dyn Fn(State, Option<&Error>) + Send + Sync;

pub struct Config {
    pub transport: Arc<dyn Transport>,
    pub options: Options,
    pub store: Arc<dyn SeqStore>,
    /// `None` waits 100 ms, doubling to 5 s, with jitter.
    pub backoff: Option<Arc<Backoff>>,
    /// Failed dials in a row before the state turns offline; 0 is 3.
    pub offline_after: u32,
    pub on_state: Option<Arc<OnState>>,
    /// For the fault suite only.
    pub intercept: Option<Arc<Intercept>>,
}

struct Inner {
    state: State,
    error: Option<Error>,
    conn: Option<Conn>,
    /// Links attached so far.
    link_gen: u64,
    sessions: HashMap<String, Arc<session::State>>,
}

/// A session opened while a link was up, with that link's number.
type Opened = (u64, Arc<session::State>);

pub(crate) struct Shared {
    config: Config,
    /// Names this client in `Attach`, so the runner can tell its stale links apart.
    owner: String,
    inner: Mutex<Inner>,
    changed: watch::Sender<()>,
    opened: mpsc::UnboundedSender<Opened>,
    /// Fired by `close`.
    cancel: CancellationToken,
    /// Fired when the driver ended.
    ended: CancellationToken,
    /// Set before a stop with exit: the daemon closes the link on purpose, and a redial would
    /// start a fresh daemon.
    leaving: AtomicBool,
}

impl Shared {
    pub(crate) fn intercept(&self) -> Option<&Intercept> {
        self.config.intercept.as_deref()
    }

    pub(crate) fn store(&self) -> &dyn SeqStore {
        self.config.store.as_ref()
    }

    /// Ends a session and forgets it.
    pub(crate) fn end(&self, session: &Arc<session::State>, error: Option<Error>) {
        if let Some(error) = &error {
            let kind = error.kind();
            tracing::debug!(scope = "runner", session = %session.id, kind, "session ended");
        }
        session.finish(error);
        let mut inner = lock(&self.inner);
        if inner
            .sessions
            .get(&session.id)
            .is_some_and(|held| Arc::ptr_eq(held, session))
        {
            inner.sessions.remove(&session.id);
        }
    }

    fn end_sessions(&self, error: &Error) {
        let open: Vec<_> = lock(&self.inner).sessions.values().cloned().collect();
        for session in open {
            self.end(&session, Some(error.clone()));
        }
    }

    fn set_state(&self, state: State, error: Option<Error>) {
        {
            let mut inner = lock(&self.inner);
            inner.state = state;
            inner.error.clone_from(&error);
        }
        self.changed.send_replace(());
        tracing::debug!(scope = "runner", transport = self.config.transport.name(), %state, "state");
        if let Some(on_state) = &self.config.on_state {
            on_state(state, error.as_ref());
        }
    }

    /// Skips a repeat of the current state.
    fn set_state_once(&self, state: State, error: Error) {
        if lock(&self.inner).state != state {
            self.set_state(state, Some(error));
        }
    }

    /// The current link, without waiting for one.
    pub(crate) fn live(&self) -> Result<Conn, Error> {
        let inner = lock(&self.inner);
        match (&inner.conn, inner.state) {
            (Some(conn), State::Connected) => Ok(conn.clone()),
            _ => Err(Error::NotLinked),
        }
    }

    /// Writes a message with no reply. Offline it fails at once, so typing never queues.
    pub(crate) async fn send(&self, message: Message) -> Result<(), Error> {
        self.live()?.send(message).await
    }

    pub(crate) async fn signal(&self, session: &str, signal: i64) -> Result<(), Error> {
        let signal = message::Signal {
            session: session.to_owned(),
            sig: signal,
            ..message::Signal::default()
        };
        self.send(signal.into()).await
    }

    async fn wait(&self) -> Result<Conn, Error> {
        let mut changed = self.changed.subscribe();
        loop {
            {
                let inner = lock(&self.inner);
                match (inner.state, &inner.conn) {
                    (State::Closed, _) => return Err(Error::Closed),
                    (State::Failed, _) => {
                        return Err(inner.error.clone().unwrap_or(Error::Closed));
                    }
                    (State::Connected, Some(conn)) if !conn.is_done() => return Ok(conn.clone()),
                    _ => {}
                }
            }
            // The sender lives as long as `self`.
            changed.changed().await.ok();
        }
    }

    /// Runs `request` on a live link and, when the link dies under it, again on the next one.
    /// Only for requests that are safe to repeat.
    async fn on_link<T, F>(&self, request: impl Fn(Conn) -> F) -> Result<T, Error>
    where
        F: Future<Output = Result<T, Error>>,
    {
        loop {
            let conn = self.wait().await?;
            match request(conn).await {
                Err(Error::LinkLost) => {}
                answer => return answer,
            }
        }
    }

    pub(crate) async fn forget(&self, session: &str) -> Result<(), Error> {
        let forgotten = self.on_link(async |conn| conn.forget(session).await).await;
        match forgotten {
            // Gone already, which makes a retry after a link drop safe.
            Err(Error::Runner(error)) if error.code == message::CODE_NO_SESSION => Ok(()),
            other => other,
        }
    }

    /// Dials until it succeeds, the client closes or the runner refuses it.
    async fn connect(&self, first: bool) -> Result<(Conn, Driver), Error> {
        let mut waits = match &self.config.backoff {
            Some(backoff) => backoff(),
            None => Box::new(
                ExponentialBuilder::new()
                    .with_min_delay(FIRST_WAIT)
                    .with_factor(2.0)
                    .with_max_delay(MAX_WAIT)
                    .with_jitter()
                    .without_max_times()
                    .build(),
            ),
        };
        let offline_after = match self.config.offline_after {
            0 => OFFLINE_AFTER,
            set => set,
        };
        let transport = self.config.transport.as_ref();
        let mut failed = 0u32;
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Closed);
            }
            let options = self.config.options.clone();
            let error = match Conn::dial(&self.cancel, transport, options).await {
                Ok(dialed) => return Ok(dialed),
                Err(DialError::Cancelled) => return Err(Error::Closed),
                Err(error) => error,
            };
            if error.permanent() {
                return Err(Error::Refused(Arc::new(error)));
            }
            failed = failed.saturating_add(1);
            tracing::info!(
                scope = "runner",
                transport = transport.name(),
                attempt = failed,
                kind = error.kind(),
                "dial failed"
            );
            let error = Error::Refused(Arc::new(error));
            if failed >= offline_after {
                self.set_state_once(State::Offline, error);
            } else if !first {
                self.set_state_once(State::Reconnecting, error);
            }
            let wait = waits.next().unwrap_or(MAX_WAIT);
            tokio::select! {
                () = self.cancel.cancelled() => return Err(Error::Closed),
                () = sleep(wait) => {}
            }
        }
    }
}

/// Lets a lost link be redialed again when a stop with exit fails or its caller gives up.
struct Leaving<'a>(&'a AtomicBool);

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Closes the client for its waiters and sessions, however the driver ended.
struct Ending(Arc<Shared>);

impl Drop for Ending {
    fn drop(&mut self) {
        let shared = &self.0;
        shared.cancel.cancel();
        let (state, conn) = {
            let mut inner = lock(&shared.inner);
            (inner.state, inner.conn.take())
        };
        if let Some(conn) = conn {
            conn.close();
        }
        if !matches!(state, State::Failed | State::Closed) {
            shared.set_state(State::Closed, None);
        }
        shared.end_sessions(&Error::Closed);
        shared.ended.cancel();
    }
}

/// The reconnect loop, and the only writer of the state.
async fn run(shared: Arc<Shared>, mut opened: mpsc::UnboundedReceiver<Opened>, _ending: Ending) {
    let mut first = true;
    loop {
        let (conn, mut link) = match shared.connect(first).await {
            Ok(dialed) => dialed,
            Err(Error::Closed) => break,
            // A refusal that lost the race with `close` is no failure to report.
            Err(_) if shared.cancel.is_cancelled() => break,
            Err(error) => {
                shared.set_state(State::Failed, Some(error.clone()));
                shared.end_sessions(&error);
                return;
            }
        };
        first = false;
        if shared.cancel.is_cancelled() {
            // Closed while dialing: an attach sent now could supersede a replacement client's.
            conn.close();
            drop(conn);
            link.await;
            break;
        }
        let mut pumps = FuturesUnordered::new();
        let link_gen = {
            let mut inner = lock(&shared.inner);
            inner.link_gen += 1;
            conn.set_owner(&shared.owner, inner.link_gen);
            inner.conn = Some(conn.clone());
            for session in inner.sessions.values() {
                pumps.push(pump(shared.clone(), session.clone(), conn.clone()));
            }
            inner.link_gen
        };
        shared.set_state(State::Connected, None);
        let mut link_done = false;
        loop {
            tokio::select! {
                () = &mut link => {
                    link_done = true;
                    break;
                }
                () = conn.done() => break,
                () = shared.cancel.cancelled() => break,
                Some((of, session)) = opened.recv() => {
                    if of == link_gen {
                        pumps.push(pump(shared.clone(), session, conn.clone()));
                    }
                }
                Some(()) = pumps.next(), if !pumps.is_empty() => {}
            }
        }
        conn.close();
        lock(&shared.inner).conn = None;
        drop(conn);
        let ending = || shared.cancel.is_cancelled() || shared.leaving.load(Ordering::SeqCst);
        // Said before the join: a peer handler may take a while to end, and no call has a link.
        if !ending() {
            shared.set_state(State::Reconnecting, Some(Error::LinkLost));
        }
        // The link closes in order, and no pump of it is left: a session never has two.
        tokio::join!(
            async {
                if !link_done {
                    link.await;
                }
            },
            async { while pumps.next().await.is_some() {} },
        );
        if ending() {
            break;
        }
        // A stop with exit may have been given up during the join.
        shared.set_state_once(State::Reconnecting, Error::LinkLost);
    }
    shared.set_state(State::Closed, None);
    shared.end_sessions(&Error::Closed);
}

struct Handle {
    shared: Arc<Shared>,
    _cancel: DropGuard,
}

/// A client of one runner. Cloning shares it; dropping the last clone closes it without waiting.
#[derive(Clone)]
pub struct Client(Arc<Handle>);

impl Client {
    /// Returns at once. Nothing dials until the returned [`Driver`] runs.
    #[must_use = "nothing dials until the driver runs"]
    pub fn new(config: Config) -> (Client, Driver) {
        let (opened, receive) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            config,
            owner: new_id(),
            inner: Mutex::new(Inner {
                state: State::Connecting,
                error: None,
                conn: None,
                link_gen: 0,
                sessions: HashMap::new(),
            }),
            changed: watch::Sender::new(()),
            opened,
            cancel: CancellationToken::new(),
            ended: CancellationToken::new(),
            leaving: AtomicBool::new(false),
        });
        let ending = Ending(shared.clone());
        let driver = Box::pin(run(shared.clone(), receive, ending));
        let cancel = shared.cancel.clone().drop_guard();
        let handle = Handle {
            shared,
            _cancel: cancel,
        };
        (Client(Arc::new(handle)), driver)
    }

    fn shared(&self) -> &Arc<Shared> {
        &self.0.shared
    }

    /// The link state and the error behind a failed, offline or reconnecting one.
    pub fn state(&self) -> (State, Option<Error>) {
        let inner = lock(&self.shared().inner);
        (inner.state, inner.error.clone())
    }

    /// Ends the link and every session, and waits for the driver to end. Agents keep running in
    /// the daemon. Not for use inside a handler: it waits for that handler.
    pub async fn close(&self) {
        self.shared().cancel.cancel();
        self.shared().ended.cancelled().await;
    }

    /// Waits for a live link. A failed or closed client gives its error.
    pub async fn wait(&self) -> Result<Conn, Error> {
        self.shared().wait().await
    }

    /// Spawns a session. It is idempotent on the id, so a request cut by a link drop is sent
    /// again on the next link.
    pub async fn start(&self, spec: message::SpawnSpec) -> Result<message::Spawned, Error> {
        self.shared()
            .on_link(async |conn| conn.start(spec.clone()).await)
            .await
    }

    /// Every session the runner holds.
    pub async fn list(&self) -> Result<Vec<message::SessionInfo>, Error> {
        self.shared().on_link(async |conn| conn.list().await).await
    }

    /// The sessions whose child still runs.
    pub async fn live(&self) -> Result<Vec<message::SessionInfo>, Error> {
        let mut sessions = self.list().await?;
        sessions.retain(|session| session.running);
        Ok(sessions)
    }

    /// Ends every running session and gives their ids. With `exit` the daemon closes after
    /// answering: the request is sent once, a link lost under it counts as done, and the client
    /// closes itself.
    pub async fn stop_all(&self, grace: Duration, exit: bool) -> Result<Vec<String>, Error> {
        let shared = self.shared();
        if !exit {
            return shared
                .on_link(async |conn| conn.stop_all(grace, false).await)
                .await;
        }
        let conn = shared.live()?;
        shared.leaving.store(true, Ordering::SeqCst);
        let leaving = Leaving(&shared.leaving);
        let stopped = match conn.stop_all(grace, true).await {
            Ok(stopped) => stopped,
            Err(Error::LinkLost) => Vec::new(),
            Err(error) => return Err(error),
        };
        // The daemon is closing: the flag stays set.
        std::mem::forget(leaving);
        self.close().await;
        Ok(stopped)
    }

    /// Where the agent of `terminal` reaches the daemon's hook endpoint.
    pub async fn hook_env(&self, terminal: &str) -> Result<message::HookEnvReply, Error> {
        self.shared()
            .on_link(async |conn| conn.hook_env(terminal).await)
            .await
    }

    /// Where agents reach the daemon's MCP proxy.
    pub async fn mcp_env(&self) -> Result<message::McpEnvReply, Error> {
        self.shared()
            .on_link(async |conn| conn.mcp_env().await)
            .await
    }

    /// Deletes an exited session on the runner. One already gone counts as done.
    pub async fn forget(&self, session: &str) -> Result<(), Error> {
        self.shared().forget(session).await
    }

    /// Signals a session's process group with no attach, so a session this client cannot follow
    /// can still be stopped. Offline it fails at once.
    pub async fn signal(&self, session: &str, signal: i64) -> Result<(), Error> {
        self.shared().signal(session, signal).await
    }

    /// The file ops of `root`, an absolute folder on the runner's host.
    pub fn files(&self, root: &str) -> Files {
        Files::new(self.shared().clone(), root)
    }

    /// Attaches a session from its stored sequence number and applies records until it exits, is
    /// superseded, fails or is closed. It survives link loss.
    pub async fn open(&self, id: &str, handler: Arc<dyn Handler>) -> Result<Session, Error> {
        self.open_session(id, handler, false).await
    }

    /// [`Client::open`] whose first attach replays the journal from the start: records already
    /// applied go to [`Handler::repaint`].
    pub async fn open_repaint(
        &self,
        id: &str,
        handler: Arc<dyn Handler>,
    ) -> Result<Session, Error> {
        self.open_session(id, handler, true).await
    }

    async fn open_session(
        &self,
        id: &str,
        handler: Arc<dyn Handler>,
        repaint: bool,
    ) -> Result<Session, Error> {
        let shared = self.shared();
        let last = shared
            .store()
            .last_seq(id)
            .await
            .map_err(|error| Error::LoadSeq {
                session: id.to_owned(),
                error: Arc::new(error),
            })?;
        let state = session::State::new(id, handler, last, repaint);
        let mut inner = lock(&shared.inner);
        match inner.state {
            State::Failed => return Err(inner.error.clone().unwrap_or(Error::Closed)),
            State::Closed => return Err(Error::Closed),
            _ if shared.cancel.is_cancelled() => return Err(Error::Closed),
            _ => {}
        }
        if inner.sessions.contains_key(id) {
            return Err(Error::AlreadyOpen(id.to_owned()));
        }
        inner.sessions.insert(id.to_owned(), state.clone());
        // Keyed on the link, not on the state: the link is published before the state turns
        // connected, and a session opened in between would have no pump.
        if inner.conn.is_some() {
            // The driver is gone only once the client closed, checked above under this lock.
            shared.opened.send((inner.link_gen, state.clone())).ok();
        }
        drop(inner);
        Ok(Session {
            state,
            shared: shared.clone(),
        })
    }
}
