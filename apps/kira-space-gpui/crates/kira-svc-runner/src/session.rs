//! A terminal whose child a runner holds, behind the terminal's backend trait. The child outlives
//! this process: a quit can leave it running, and a later open reads what it wrote.
//!
//! No task is started here: [`Backend::pump`] drives the redraw timer beside the session.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use bytes::Bytes;
use futures_util::future::BoxFuture;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use kira_runner_client::{BoxError, Client, Error, Handler, Session};
use kira_runner_journal::Kind;
use kira_runner_proto::hook_fallback::decision_fallback;
use kira_runner_proto::message::{Record, Tag};
use kira_runner_proto::payload::{self, ExitPayload, HookPayload};
use kira_svc_terminal::backend::{Backend, CloseCause, Exit, OnData, Size, Timings};
use rustix::process::Pid;
use tokio::sync::{Notify, SetOnce};
use tokio::time::{sleep_until, timeout, timeout_at};
use tokio_util::sync::CancellationToken;

use crate::exit::{self, Outcome};
use crate::ladder::{self, Step};
use crate::redraw::{self, Redraw};
use crate::runs::{RPC, RunHost, drop_row};

/// Takes the hook records of a terminal's agent, each once.
pub trait Hooks: Send + Sync {
    /// The reply for a hook that waits for one; `None` leaves it to the fallback.
    fn take<'a>(&'a self, hook: &'a HookPayload) -> BoxFuture<'a, Option<Vec<u8>>>;
}

/// A runner session to show as a terminal.
pub struct Attach {
    pub id: String,
    pub tag: Tag,
    /// The child's pid on its runner, when known.
    pub pid: Option<i64>,
    /// Started by an earlier life of this process: the output it already applied is shown again,
    /// and the first resize makes a full-screen program draw itself.
    pub reattached: bool,
    /// Asked at a quit: leave the child running.
    pub quit_keeps: Box<dyn Fn() -> bool + Send + Sync>,
    pub timings: Timings,
    /// `None` answers a waiting hook with its fallback and drops the event.
    pub hooks: Option<Arc<dyn Hooks>>,
}

/// What the client calls for each record, kept apart from the session it holds.
struct Records {
    sink: Mutex<Option<OnData>>,
    /// The sink is in place.
    installed: CancellationToken,
    /// Nothing will read the terminal any more.
    gone: CancellationToken,
    exit: Mutex<Option<ExitPayload>>,
    hooks: Option<Arc<dyn Hooks>>,
    /// Weak: the session holds these records.
    link: SetOnce<Weak<Inner>>,
}

impl Records {
    /// Returns once the reader took `data`, so a record counts as read only then.
    async fn output(&self, data: &[u8]) -> Result<(), BoxError> {
        tokio::select! {
            biased;
            () = self.installed.cancelled() => {}
            () = self.gone.cancelled() => return Err("the terminal is no longer read".into()),
        }
        if let Some(on_data) = lock(&self.sink).as_mut() {
            on_data(Bytes::copy_from_slice(data));
        }
        Ok(())
    }

    async fn hook(&self, record: &Record) -> Result<(), BoxError> {
        let hook: HookPayload = payload::decode(&record.payload)?;
        let answer = match &self.hooks {
            Some(hooks) => hooks.take(&hook).await,
            None => {
                tracing::debug!(scope = "ade", "agent runner: hook event dropped");
                None
            }
        };
        let Some(fallback) = decision_fallback(&hook.body) else {
            return Ok(());
        };
        let reply = answer.unwrap_or_else(|| fallback.to_vec());
        if let Some(inner) = self.link.wait().await.upgrade()
            && inner.session.hook_reply(record.seq, reply).await.is_err()
        {
            // The runner denies at its time limit.
            tracing::warn!(scope = "ade", session = %inner.id, "agent runner: hook not answered");
        }
        Ok(())
    }
}

impl Handler for Records {
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        Box::pin(async move {
            if record.kind == Kind::Output as u8 {
                self.output(&record.payload).await?;
            } else if record.kind == Kind::Hook as u8 {
                self.hook(record).await?;
            } else if record.kind == Kind::Exit as u8 {
                *lock(&self.exit) = Some(payload::decode(&record.payload)?);
            }
            Ok(())
        })
    }

    /// Only output: a hook is delivered once.
    fn repaint<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        Box::pin(async move {
            if record.kind == Kind::Output as u8 {
                self.output(&record.payload).await?;
            }
            Ok(())
        })
    }
}

struct Inner {
    host: Arc<dyn RunHost>,
    id: String,
    pid: Option<Pid>,
    session: Session,
    records: Arc<Records>,
    redraw: Mutex<Redraw>,
    /// A resize went out narrow.
    nudged: Notify,
    quit_keeps: Box<dyn Fn() -> bool + Send + Sync>,
    timings: Timings,
    released: AtomicBool,
}

impl Inner {
    fn release(&self) {
        if !self.released.swap(true, Ordering::SeqCst) {
            self.host.release(&self.id);
        }
    }

    /// Sends the real size of a session that is one column narrow.
    async fn settle(&self) {
        let size = lock(&self.redraw).settle();
        if let Some(size) = size
            && self.session.resize(size.cols, size.rows).await.is_err()
        {
            tracing::debug!(scope = "ade", session = %self.id, "agent runner: size not sent");
        }
    }

    async fn follow(&self) -> Exit {
        let mut settle_at = None;
        loop {
            let due = async {
                match settle_at {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.session.done() => break,
                () = self.nudged.notified() => settle_at = Some(deadline(redraw::DELAY)),
                () = due => {
                    settle_at = None;
                    self.settle().await;
                }
            }
        }
        self.release();
        let exit = lock(&self.records.exit).take();
        self.ended(exit::outcome(self.session.error(), exit)).await
    }

    async fn ended(&self, outcome: Outcome) -> Exit {
        let lost = |error: String| Exit::Code {
            code: exit::SIGNALLED.into(),
            error,
        };
        match outcome {
            Outcome::Exited(exit) => {
                if !matches!(timeout(RPC, self.session.forget()).await, Ok(Ok(()))) {
                    tracing::warn!(scope = "ade", session = %self.id, "agent runner: not forgotten");
                }
                drop_row(self.host.as_ref(), &self.id).await;
                Exit::Code {
                    code: exit::code(&exit).into(),
                    error: String::new(),
                }
            }
            // The row stays for the next attach.
            Outcome::Detached => Exit::Detached,
            Outcome::Gone(error) => {
                drop_row(self.host.as_ref(), &self.id).await;
                lost(format!("agent runner: {error}"))
            }
            Outcome::Broken(Some(error)) => lost(format!("agent runner: {error}")),
            Outcome::Broken(None) => lost("agent runner: session ended without an exit".to_owned()),
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.records.gone.cancel();
        // The child runs on; an ended session ignores this.
        self.session.close();
        self.release();
    }
}

pub struct AgentSession(Arc<Inner>);

impl AgentSession {
    /// Attaches on `client`, the link to the daemon that holds the session. Records wait until
    /// [`Backend::pump`] gives them a reader.
    pub async fn open(
        host: Arc<dyn RunHost>,
        client: &Client,
        attach: Attach,
    ) -> Result<Self, Error> {
        let records = Arc::new(Records {
            sink: Mutex::new(None),
            installed: CancellationToken::new(),
            gone: CancellationToken::new(),
            exit: Mutex::new(None),
            hooks: attach.hooks,
            link: SetOnce::new(),
        });
        let handler = records.clone();
        let session = if attach.reattached {
            client.open_repaint(&attach.id, handler).await?
        } else {
            client.open(&attach.id, handler).await?
        };
        let pid = attach
            .pid
            .filter(|_| host.remote().is_none())
            .and_then(|pid| Pid::from_raw(i32::try_from(pid).ok()?));
        let redraw = if attach.reattached {
            Redraw::reattached()
        } else {
            Redraw::default()
        };
        host.hold(&attach.id, &attach.tag);
        let inner = Arc::new(Inner {
            host,
            id: attach.id,
            pid,
            session,
            records,
            redraw: Mutex::new(redraw),
            nudged: Notify::new(),
            quit_keeps: attach.quit_keeps,
            timings: attach.timings,
            released: AtomicBool::new(false),
        });
        // Set once, here.
        inner.records.link.set(Arc::downgrade(&inner)).ok();
        Ok(Self(inner))
    }
}

impl Backend for AgentSession {
    fn pid(&self) -> Option<Pid> {
        self.0.pid
    }

    /// Fails at once while the link is down, so typing never queues.
    fn write(&self, data: Bytes) -> BoxFuture<'_, io::Result<()>> {
        Box::pin(async move {
            let sent = self.0.session.input(data.into()).await;
            sent.map_err(io::Error::other)
        })
    }

    fn resize(&self, size: Size) -> BoxFuture<'_, io::Result<()>> {
        let step = lock(&self.0.redraw).resize(size);
        if step.settle_after.is_some() {
            self.0.nudged.notify_one();
        }
        Box::pin(async move {
            match step.send {
                Some(size) => {
                    let sent = self.0.session.resize(size.cols, size.rows).await;
                    sent.map_err(io::Error::other)
                }
                None => Ok(()),
            }
        })
    }

    /// A runner does not tell: the start folder stands.
    fn folder(&self) -> BoxFuture<'_, Option<PathBuf>> {
        Box::pin(std::future::ready(None))
    }

    fn pump(&self, on_data: OnData) -> BoxFuture<'static, Exit> {
        *lock(&self.0.records.sink) = Some(on_data);
        self.0.records.installed.cancel();
        let inner = self.0.clone();
        Box::pin(async move { inner.follow().await })
    }

    fn stop(&self, cause: CloseCause) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let inner = &self.0;
            let session = &inner.session;
            let quit_keeps = cause == CloseCause::Quit && (inner.quit_keeps)();
            let Timings { grace, kill_wait } = inner.timings;
            for step in ladder::terminal_stop(quit_keeps, grace, kill_wait) {
                if session.is_done() {
                    return;
                }
                match step {
                    Step::Signal { signal, wait } => {
                        let stopped = async {
                            // A signal that cannot be sent is followed by the next step.
                            session.signal(signal.into()).await.ok();
                            session.done().await;
                        };
                        timeout_at(deadline(wait), stopped).await.ok();
                    }
                    Step::Detach { wait } => {
                        // The terminal is left at its real size. A runner that does not
                        // answer is not waited for.
                        timeout(wait, inner.settle()).await.ok();
                        session.close();
                        timeout(wait, session.done()).await.ok();
                    }
                }
            }
        })
    }
}
