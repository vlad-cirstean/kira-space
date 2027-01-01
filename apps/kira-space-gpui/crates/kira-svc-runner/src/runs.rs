//! One headless run as a pipe session of a runner, which a quit leaves running.
//!
//! The runner client's handler outlives a call, while a run's writers are borrowed. So the handler
//! passes each record to the future of `run` or `follow`, which writes it and only then lets the
//! record count as read. A dropped future ends the session's stream.

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::run::{Env, Exit, OnStart};
use kira_runner_client::{BoxError, Client, Error, Handler, Session};
use kira_runner_journal::Kind;
use kira_runner_proto::message::{MODE_PIPE, Record, SpawnSpec, Tag};
use kira_runner_proto::payload::{self, ExitPayload, LinePayload};
use kira_svc_agents::spawn::{Child, ChildIo, PROMPT_MAX, Reattachable, SpawnError, Spawner};
use rustix::process::Pid;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::exit::{self, Outcome, SIGNALLED};
use crate::feed::{GapFeed, LineFeed};
use crate::ladder::{self, Step};
use crate::launch::{self, Environment, RunKind};
use crate::rows::{Row, Rows};

/// Bounds one request to the runner, the wait for a link included.
pub(crate) const RPC: Duration = Duration::from_secs(15);

/// A runner as a run needs it: this machine's or a host's.
pub trait RunHost: Send + Sync {
    /// The host id of its rows.
    fn id(&self) -> &str;
    /// The version of the daemon behind [`RunHost::client`].
    fn version(&self) -> &str;
    fn client(&self) -> Client;
    /// The link to the daemon of an earlier version; `None` when no daemon of it holds sessions.
    fn older<'a>(&'a self, version: &'a str) -> BoxFuture<'a, Result<Option<Client>, BoxError>>;
    fn rows(&self) -> &dyn Rows;
    /// `None` on this machine.
    fn remote(&self) -> Option<&dyn Remote> {
        None
    }
    /// The session is followed until [`RunHost::release`].
    fn hold(&self, _session: &str, _tag: &Tag) {}
    fn release(&self, _session: &str) {}
}

/// What a host adds: its shell, and the files a command needs there.
pub trait Remote: Send + Sync {
    /// Empty means the default shell.
    fn shell(&self) -> &str;
    /// This machine's environment, which never goes to the host.
    fn desktop_env(&self) -> &Env;
    /// Copies the files `command` names into the host and gives the command with their names
    /// there.
    fn ship<'a>(
        &'a self,
        session: &'a str,
        command: &'a str,
    ) -> BoxFuture<'a, Result<String, BoxError>>;
    /// Removes what [`Remote::ship`] copied, so its tokens do not outlive the session.
    fn unship<'a>(&'a self, session: &'a str) -> BoxFuture<'a, ()>;
}

/// The runner, its daemon or the row no longer holds the session.
#[derive(Debug)]
pub struct Gone;

impl fmt::Display for Gone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("agent runner: session is gone")
    }
}

impl StdError for Gone {}

#[derive(Debug)]
struct Message(String);

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl StdError for Message {}

/// Removes the row of a session and what was shipped for it.
pub(crate) async fn drop_row(host: &dyn RunHost, session: &str) {
    if host.rows().delete(session).await.is_err() {
        tracing::warn!(
            scope = "ade",
            session,
            "agent runner: session row not deleted"
        );
    }
    if let Some(remote) = host.remote() {
        remote.unship(session).await;
    }
}

/// One headless run, keyed by its run id.
pub struct Run {
    host: Arc<dyn RunHost>,
    id: String,
    kind: RunKind,
    detach: Box<dyn Fn() -> bool + Send + Sync>,
    on_gap: Option<Box<dyn Fn() + Send + Sync>>,
}

impl Run {
    /// `detach`, when true for a cancelled run, leaves the child running: a quit, not a stop.
    pub fn new(
        host: Arc<dyn RunHost>,
        id: impl Into<String>,
        kind: RunKind,
        detach: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            host,
            id: id.into(),
            kind,
            detach: Box::new(detach),
            on_gap: None,
        }
    }

    /// For a run whose output is stored: `on_gap` is called once when the runner lost output the
    /// run had not read.
    #[must_use]
    pub fn on_gap(mut self, on_gap: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_gap = Some(Box::new(on_gap));
        self
    }

    fn failed(&self, what: impl fmt::Display) -> SpawnError {
        let text = format!("agent runner: run {}: {what}", self.id);
        SpawnError::Failed(Box::new(Message(text)))
    }

    /// The spawn of `child`, shipped into the host when there is one.
    async fn spec(
        &self,
        argv: Vec<OsString>,
        env: Env,
        dir: Option<PathBuf>,
        prompt: Vec<u8>,
    ) -> io::Result<SpawnSpec> {
        let mut argv = argv.into_iter().map(text).collect::<io::Result<Vec<_>>>()?;
        let dir = dir.map(|dir| text(dir.into_os_string())).transpose()?;
        let remote = self.host.remote();
        let env = match remote {
            Some(remote) => launch::host_env(env, remote.desktop_env()),
            None => env,
        };
        let env = env.into_iter().map(entry).collect::<io::Result<Vec<_>>>()?;
        let env = match remote {
            Some(remote) => {
                argv = launch::host_argv(argv, remote.shell());
                // The last word of the script names files of this machine.
                if argv.len() > 1
                    && let Some(last) = argv.last_mut()
                {
                    *last = timeout(RPC, remote.ship(&self.id, last))
                        .await
                        .map_err(io::Error::other)?
                        .map_err(io::Error::other)?;
                }
                Environment::Host(env)
            }
            None => Environment::Local(env),
        };
        Ok(launch::pipe(
            &self.id,
            self.kind,
            argv,
            env,
            dir.unwrap_or_default(),
            prompt,
        ))
    }

    async fn start(
        &self,
        cancel: &CancellationToken,
        client: &Client,
        spec: io::Result<SpawnSpec>,
    ) -> Result<i64, SpawnError> {
        let spec = spec.map_err(SpawnError::Start)?;
        let started = tokio::select! {
            started = timeout(RPC, client.start(spec)) => started,
            () = cancel.cancelled() => return Err(start_error("cancelled")),
        };
        match started {
            Ok(Ok(spawned)) => Ok(spawned.pid),
            // The client closed before the child began: the same as a link lost after it.
            Ok(Err(Error::Closed)) => Err(SpawnError::Detached),
            Ok(Err(error)) => Err(start_error(error)),
            Err(elapsed) => Err(start_error(elapsed)),
        }
    }

    fn started<'a>(&self, pid: i64, on_start: Option<OnStart<'a>>) -> Option<Box<dyn Send + 'a>> {
        if self.host.remote().is_some() {
            return None;
        }
        let pid = Pid::from_raw(i32::try_from(pid).ok()?)?;
        on_start.map(|then| then(pid))
    }

    async fn attach(
        &self,
        cancel: &CancellationToken,
        client: &Client,
        io: ChildIo<'_>,
    ) -> Result<Exit, SpawnError> {
        let _held = Held::new(self.host.as_ref(), &self.id, &self.kind.tag(&self.id));
        let gap = match &self.on_gap {
            Some(_) => {
                let last = self.host.rows().last_seq(&self.id).await;
                Some(GapFeed::new(last.map_err(|error| self.failed(error))?))
            }
            None => None,
        };
        let (send, records) = mpsc::channel(1);
        let session = match client.open(&self.id, Arc::new(Relay(send))).await {
            Ok(session) => Open(session),
            Err(Error::Closed) => return Err(SpawnError::Detached),
            Err(error) => return Err(self.failed(format_args!("attach: {error}"))),
        };
        let reading = Reading {
            lines: LineFeed::default(),
            gap,
            on_gap: self.on_gap.as_deref(),
            exit: None,
        };
        self.follow_session(cancel, &session.0, records, reading, io)
            .await
    }

    /// Reads the session to its end, stopping the child on a cancel or at its time limit.
    async fn follow_session(
        &self,
        cancel: &CancellationToken,
        session: &Session,
        mut records: mpsc::Receiver<Handed>,
        mut reading: Reading<'_>,
        io: ChildIo<'_>,
    ) -> Result<Exit, SpawnError> {
        let mut steps = ladder::run_stop(io.grace).into_iter();
        let (mut timed_out, mut cancelled, mut stopping) = (false, false, false);
        // The run's limit, then the time of the stop step in hand.
        let timer = sleep(io.timeout);
        tokio::pin!(timer);
        loop {
            tokio::select! {
                Some((record, written)) = records.recv() => {
                    let taken = reading.take(&record, io.stdout, io.stderr);
                    // The handler left: the session is ending.
                    written.send(taken).ok();
                    continue;
                }
                () = session.done() => break,
                () = &mut timer => timed_out |= !stopping,
                () = cancel.cancelled(), if !stopping => {
                    if (self.detach)() {
                        return Err(SpawnError::Detached);
                    }
                    cancelled = true;
                }
            }
            stopping = true;
            let Some(Step::Signal { signal, wait }) = steps.next() else {
                return Err(self.failed("did not stop"));
            };
            timer.set(sleep(wait));
            // A signal that cannot be sent is followed by the next step.
            timeout(wait, session.signal(signal.into())).await.ok();
        }
        self.settle(session, reading.exit, timed_out, cancelled, cancel)
            .await
    }

    async fn settle(
        &self,
        session: &Session,
        exit: Option<ExitPayload>,
        timed_out: bool,
        cancelled: bool,
        cancel: &CancellationToken,
    ) -> Result<Exit, SpawnError> {
        match exit::outcome(session.error(), exit) {
            Outcome::Exited(exit) => {
                if !matches!(timeout(RPC, session.forget()).await, Ok(Ok(()))) {
                    tracing::warn!(scope = "ade", run = %self.id, "agent runner: run not forgotten");
                }
                drop_row(self.host.as_ref(), &self.id).await;
                let code = exit::code(&exit);
                Ok(Exit {
                    code,
                    signal: i32::try_from(exit.signal)
                        .ok()
                        .filter(|&signal| signal != 0),
                    timed_out,
                    // A signal death after a cancel is a cancel, whichever was seen first.
                    cancelled: cancelled
                        || (!timed_out && code == SIGNALLED && cancel.is_cancelled()),
                    incomplete: false,
                })
            }
            Outcome::Detached => Err(SpawnError::Detached),
            Outcome::Gone(error) => {
                drop_row(self.host.as_ref(), &self.id).await;
                Err(self.failed(error))
            }
            Outcome::Broken(Some(error)) => Err(self.failed(error)),
            Outcome::Broken(None) => Err(self.failed("the runner lost the child's exit")),
        }
    }
}

impl Spawner for Run {
    /// A child of a host gets no `on_start`: its pid names no process of this machine.
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        child: Child<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        Box::pin(async move {
            let Child {
                argv,
                env,
                dir,
                stdin,
                io,
                on_start,
            } = child;
            // The start message has a frame limit.
            if stdin.len() > PROMPT_MAX {
                return Err(start_error("prompt too long for a runner"));
            }
            let row = Row {
                session: self.id.clone(),
                host: self.host.id().to_owned(),
                runner_version: self.host.version().to_owned(),
                mode: MODE_PIPE,
                owner: self.id.clone(),
            };
            self.host.rows().put(row).await.map_err(start_error)?;
            let client = self.host.client();
            let spec = self.spec(argv, env, dir, stdin).await;
            let pid = match self.start(cancel, &client, spec).await {
                Ok(pid) => pid,
                Err(error) => {
                    drop_row(self.host.as_ref(), &self.id).await;
                    return Err(error);
                }
            };
            let _tracked = self.started(pid, on_start);
            self.attach(cancel, &client, io).await
        })
    }
}

impl Reattachable for Run {
    fn follow<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        io: ChildIo<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        Box::pin(async move {
            let gone = || SpawnError::Failed(Box::new(Gone));
            let row = self.host.rows().get(&self.id).await;
            let row = row
                .map_err(|error| self.failed(error))?
                .filter(|row| row.host == self.host.id())
                .ok_or_else(gone)?;
            let client = if row.runner_version == self.host.version() {
                self.host.client()
            } else {
                let older = self.host.older(&row.runner_version).await;
                older
                    .map_err(|error| self.failed(error))?
                    .ok_or_else(gone)?
            };
            self.attach(cancel, &client, io).await
        })
    }
}

fn start_error(error: impl Into<BoxError>) -> SpawnError {
    SpawnError::Start(io::Error::other(error))
}

/// The protocol carries text. The error names no value.
fn text(value: OsString) -> io::Result<String> {
    value.into_string().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "agent runner: argument or variable that is not UTF-8",
        )
    })
}

fn entry((name, value): (OsString, OsString)) -> io::Result<String> {
    Ok(format!("{}={}", text(name)?, text(value)?))
}

/// One record on its way to the run, and the way back for what became of it.
type Handed = (Record, oneshot::Sender<Result<(), BoxError>>);

struct Relay(mpsc::Sender<Handed>);

impl Handler for Relay {
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        Box::pin(async move {
            let (written, wrote) = oneshot::channel();
            let left = || BoxError::from("the run is no longer read");
            let handed = self.0.send((record.clone(), written)).await;
            handed.map_err(|_| left())?;
            wrote.await.map_err(|_| left())?
        })
    }
}

struct Reading<'a> {
    lines: LineFeed,
    gap: Option<GapFeed>,
    on_gap: Option<&'a (dyn Fn() + Send + Sync)>,
    exit: Option<ExitPayload>,
}

impl Reading<'_> {
    fn take(
        &mut self,
        record: &Record,
        stdout: &mut (dyn FnMut(&[u8]) + Send),
        stderr: &mut (dyn FnMut(&[u8]) + Send),
    ) -> Result<(), BoxError> {
        if let (Some(gap), Some(on_gap)) = (&mut self.gap, self.on_gap)
            && gap.lost(record.seq, record.kind)
        {
            on_gap();
        }
        if record.kind == Kind::Line as u8 {
            let line: LinePayload = payload::decode(&record.payload)?;
            let to_stderr = line.stream == kira_runner_proto::message::STREAM_STDERR;
            if let Some(bytes) = self.lines.push(line) {
                if to_stderr {
                    stderr(&bytes);
                } else {
                    stdout(&bytes);
                }
            }
        } else if record.kind == Kind::Exit as u8 {
            self.exit = Some(payload::decode(&record.payload)?);
        }
        Ok(())
    }
}

/// A session whose stream ends with its reader.
struct Open(Session);

impl Drop for Open {
    fn drop(&mut self) {
        // The child runs on; an ended session ignores this.
        self.0.close();
    }
}

struct Held<'a> {
    host: &'a dyn RunHost,
    session: &'a str,
}

impl<'a> Held<'a> {
    fn new(host: &'a dyn RunHost, session: &'a str, tag: &Tag) -> Self {
        host.hold(session, tag);
        Self { host, session }
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.host.release(self.session);
    }
}
