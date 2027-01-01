//! Every session of one daemon.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, join_all};
use kira_base::sync::lock;
use kira_process::{Pid, Signal, signal_group};
use kira_runner_journal::{Cancel, Kind, Session as Journal, SessionOptions};
use kira_runner_proto::message::{META_SPAWN, MODE_PIPE, MODE_PTY, SessionInfo, SpawnSpec};
use kira_runner_proto::payload::{self, ExitPayload, MetaPayload};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::config::{ChildEnv, Config};
use crate::error::Error;
use crate::meta::Meta;
use crate::runtime::{Spawner, Starter};
use crate::session::{Opened, Session};
use crate::sink::{HookError, HookSink, OnSeq};
use crate::spawn;

const MAX_ID: usize = 128;

/// A session id is also the name of its folder.
fn is_session_id(id: &str) -> bool {
    id.len() <= MAX_ID
        && id.starts_with(|first: char| first.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

/// Reserves a session id while its child starts, so a slow start (a journal open, a wait for
/// disk space) never holds the table.
struct Pending {
    digest: String,
    cancel: Cancel,
    done: CancellationToken,
}

#[derive(Default)]
struct Table {
    sessions: BTreeMap<String, Arc<Session>>,
    starting: HashMap<String, Pending>,
    closed: bool,
}

/// Releases the id of a start, also one that panicked.
struct Reservation {
    inner: Arc<Inner>,
    id: String,
    done: CancellationToken,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        lock(&self.inner.table).starting.remove(&self.id);
        self.done.cancel();
    }
}

struct Inner {
    config: Arc<Config>,
    root: PathBuf,
    spawner: Spawner,
    starter: Arc<Starter>,
    env: Arc<ChildEnv>,
    table: Mutex<Table>,
}

/// Clones share the sessions.
#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

impl Manager {
    /// Opens the journals an earlier daemon left. A session whose child ran then is ended: its
    /// leftover process group is killed (macOS has no parent-death signal) and an exit record
    /// marked lost closes the journal. Blocks; `starter` must live as long as the manager.
    pub fn open(
        config: Arc<Config>,
        spawner: Spawner,
        starter: Arc<Starter>,
        env: Arc<ChildEnv>,
    ) -> io::Result<Self> {
        let root = config.state.join("journal");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)?;
        let inner = Arc::new(Inner {
            config,
            root,
            spawner,
            starter,
            env,
            table: Mutex::default(),
        });
        for entry in std::fs::read_dir(&inner.root)? {
            let entry = entry?;
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            if !entry.file_type()?.is_dir() || !is_session_id(&id) {
                continue;
            }
            match inner.reopen(&id) {
                Ok(session) => {
                    lock(&inner.table).sessions.insert(id, session);
                }
                Err(error) => {
                    tracing::error!(session = %id, error = %error.kind(), "journal not reopened");
                }
            }
        }
        Ok(Self { inner })
    }

    /// Starts a session, or returns the existing one when id and spec match, so a retried spawn
    /// never starts a second agent. The flag says whether this call started a child. A caller
    /// that goes away does not stop the start.
    pub async fn create(&self, spec: SpawnSpec) -> Result<(Arc<Session>, bool), Error> {
        if !is_session_id(&spec.session) {
            return Err(Error::BadSession);
        }
        if spec.argv.is_empty() || (spec.mode != MODE_PTY && spec.mode != MODE_PIPE) {
            return Err(Error::BadSpec);
        }
        let digest = spec.digest().map_err(|_| Error::BadSpec)?;
        let cancel = Cancel::default();
        let done = CancellationToken::new();
        loop {
            let pending = {
                let mut table = lock(&self.inner.table);
                if table.closed {
                    return Err(Error::Closed);
                }
                if let Some(session) = table.sessions.get(&spec.session) {
                    if session.digest() != digest {
                        return Err(Error::SpecConflict);
                    }
                    return Ok((Arc::clone(session), false));
                }
                match table.starting.get(&spec.session) {
                    Some(pending) if pending.digest != digest => return Err(Error::SpecConflict),
                    Some(pending) => pending.done.clone(),
                    None => {
                        let pending = Pending {
                            digest: digest.clone(),
                            cancel: cancel.clone(),
                            done: done.clone(),
                        };
                        table.starting.insert(spec.session.clone(), pending);
                        break;
                    }
                }
            };
            // Then the id is published, or the start failed and this call may try it.
            pending.cancelled().await;
        }
        let reservation = Reservation {
            inner: Arc::clone(&self.inner),
            id: spec.session.clone(),
            done,
        };
        let (answer, result) = oneshot::channel();
        let inner = Arc::clone(&self.inner);
        self.inner.spawner.spawn(async move {
            let started = inner.start(spec, digest, cancel).await;
            let result = match started {
                Ok(session) => inner.publish(session).await,
                Err(error) => Err(error),
            };
            drop(reservation);
            drop(answer.send(result));
        });
        result
            .await
            .map_err(|_| Error::Closed)?
            .map(|session| (session, true))
    }

    pub fn session(&self, id: &str) -> Option<Arc<Session>> {
        lock(&self.inner.table).sessions.get(id).cloned()
    }

    fn sessions(&self) -> Vec<Arc<Session>> {
        lock(&self.inner.table).sessions.values().cloned().collect()
    }

    /// Every session, ordered by id.
    pub fn list(&self) -> Vec<SessionInfo> {
        self.sessions()
            .iter()
            .map(|session| session.info())
            .collect()
    }

    /// How many sessions have a running child.
    pub fn live(&self) -> usize {
        self.sessions()
            .iter()
            .filter(|session| session.is_running())
            .count()
    }

    /// Deletes an ended session and its journal. The desktop calls it after it applied the exit.
    pub async fn remove(&self, id: &str) -> Result<(), Error> {
        let session = {
            let mut table = lock(&self.inner.table);
            let session = table.sessions.get(id).ok_or(Error::NoSession)?;
            if session.is_running() {
                return Err(Error::Running);
            }
            table.sessions.remove(id).ok_or(Error::NoSession)?
        };
        // The exit's meta write is the last thing a session does; deleting earlier races it.
        session.done().cancelled().await;
        session.remove().await
    }

    /// Hangs up every running child's group, kills the groups still alive after `grace`, and
    /// returns the ids it stopped, sorted. A session created meanwhile keeps running.
    pub async fn stop_all(&self, grace: Duration) -> Vec<String> {
        let mut running = self.sessions();
        running.retain(|session| session.is_running());
        for session in &running {
            // An error means it ended just now.
            drop(session.signal(Signal::HUP));
        }
        let ids = running
            .iter()
            .map(|session| session.id().to_owned())
            .collect();
        if tokio::time::timeout(grace, all_done(&running))
            .await
            .is_ok()
        {
            return ids;
        }
        for session in &running {
            drop(session.kill());
        }
        let limit = self.inner.config.drain_grace + Duration::from_secs(1);
        if tokio::time::timeout(limit, all_done(&running))
            .await
            .is_err()
        {
            tracing::warn!(
                sessions = running.len(),
                "sessions still running after a kill"
            );
        }
        ids
    }

    /// Ends every child, waits for their exit records and closes the journals.
    pub async fn close(&self) {
        let (sessions, pending) = {
            let mut table = lock(&self.inner.table);
            if table.closed {
                return;
            }
            table.closed = true;
            let sessions: Vec<_> = table.sessions.values().cloned().collect();
            let pending: Vec<_> = table
                .starting
                .values()
                .map(|start| (start.cancel.clone(), start.done.clone()))
                .collect();
            (sessions, pending)
        };
        for session in &sessions {
            drop(session.kill());
        }
        // A session whose journal waits on a full disk cannot finish: the cancel ends that
        // wait, so its output counts as lost and the exit can be published.
        let limit = self.inner.config.drain_grace + Duration::from_secs(1);
        if tokio::time::timeout(limit, all_done(&sessions))
            .await
            .is_err()
        {
            for session in &sessions {
                session.cancel.cancel();
            }
            all_done(&sessions).await;
        }
        for session in &sessions {
            session.stop().await;
        }
        for (cancel, _) in &pending {
            cancel.cancel();
        }
        for (_, done) in &pending {
            done.cancelled().await;
        }
    }
}

async fn all_done(sessions: &[Arc<Session>]) {
    join_all(sessions.iter().map(|session| session.done().cancelled())).await;
}

impl Inner {
    /// The journal options of one session, and its flag for a full disk.
    fn journal_options(&self) -> (SessionOptions, Arc<AtomicBool>) {
        let paused = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&paused);
        let mut options = self.config.journal.clone();
        // The group commit owns the syncs.
        options.sync_interval = None;
        options.on_pause = Some(Arc::new(move |on| flag.store(on, Ordering::Relaxed)));
        (options, paused)
    }

    fn open_session(
        &self,
        id: &str,
        dir: &Path,
        meta: Meta,
        cancel: Cancel,
    ) -> io::Result<Arc<Session>> {
        let (options, paused) = self.journal_options();
        let journal = Journal::open(dir, options).map_err(io::Error::other)?;
        Ok(Session::new(Opened {
            id: id.to_owned(),
            dir: dir.to_owned(),
            config: Arc::clone(&self.config),
            spawner: self.spawner.clone(),
            journal,
            cancel,
            paused,
            meta,
        }))
    }

    fn reopen(&self, id: &str) -> io::Result<Arc<Session>> {
        let dir = self.root.join(id);
        let meta = Meta::read(&dir)?;
        let session = self.open_session(id, &dir, meta.clone(), Cancel::default())?;
        if meta.exited {
            session.opened_ended(meta.exit.unwrap_or_else(lost));
            return Ok(session);
        }
        kill_stale(&meta);
        // A kill between the exit record and the meta write leaves the real exit as the newest
        // record; a second, lost one would follow an exit the client may have applied.
        if let Some(exit) = journaled_exit(&session.journal) {
            session.opened_ended(exit);
            return Ok(session);
        }
        let exit = ExitPayload {
            at: session.now(),
            ..lost()
        };
        let bytes = payload::encode(&exit).map_err(io::Error::other)?;
        session
            .journal
            .append_wait(Kind::Exit, &bytes, &session.cancel)
            .map_err(io::Error::other)?;
        {
            let mut state = lock(&session.state);
            state.last = session.journal.last_seq();
            state.durable = state.last;
        }
        session.opened_ended(exit);
        Ok(session)
    }

    async fn start(
        &self,
        spec: SpawnSpec,
        digest: String,
        cancel: Cancel,
    ) -> Result<Arc<Session>, Error> {
        let dir = self.root.join(&spec.session);
        let meta = Meta {
            mode: spec.mode.clone(),
            digest,
            tag: spec.tag.clone(),
            ..Meta::default()
        };
        let session = {
            let (id, dir) = (spec.session.clone(), dir);
            let (options, paused) = self.journal_options();
            let journal = self
                .spawner
                .blocking({
                    let dir = dir.clone();
                    move || Journal::open(&dir, options)
                })
                .await
                .map_err(|_| Error::Journal)?
                .map_err(|error| Error::Io(io::Error::other(error)))?;
            Session::new(Opened {
                id,
                dir,
                config: Arc::clone(&self.config),
                spawner: self.spawner.clone(),
                journal,
                cancel,
                paused,
                meta,
            })
        };
        match self.launch(&session, spec).await {
            Ok(()) => Ok(session),
            Err(error) => {
                if session.remove().await.is_err() {
                    tracing::warn!(session = %session.id(), "failed start not removed");
                }
                Err(error)
            }
        }
    }

    /// The journal thread, the meta file, the spawn record and the child, in that order.
    async fn launch(&self, session: &Arc<Session>, spec: SpawnSpec) -> Result<(), Error> {
        session.run().map_err(Error::Io)?;
        let saved = Arc::clone(session);
        self.spawner
            .blocking(move || saved.save_meta())
            .await
            .map_err(|_| Error::Journal)?
            .map_err(Error::Io)?;
        let record = MetaPayload {
            op: META_SPAWN.to_owned(),
            mode: spec.mode.clone(),
            cols: spec.cols,
            rows: spec.rows,
            digest: session.digest().to_owned(),
            at: session.now(),
        };
        let bytes = payload::encode(&record).map_err(|_| Error::Journal)?;
        session
            .append(Kind::Meta, bytes, None)
            .await
            .map_err(|_| Error::Journal)?;
        let user = if spec.env.is_empty() {
            self.env.get().await
        } else {
            Vec::new()
        };
        let env = self.env.stamp(spawn::environment(&spec, user));
        let started = {
            let spec = spec.clone();
            self.starter
                .run(move || spawn::start_child(&spec, env))
                .await
                .map_err(Error::Io)?
                .map_err(Error::Io)?
        };
        let pid = started.pid;
        session.started(pid, started.resizer).await;
        let first = (spec.mode == MODE_PIPE && (!spec.stdin.is_empty() || spec.close_stdin))
            .then_some((spec.stdin, spec.close_stdin));
        session.write_input(started.stdin, first);
        spawn::supervise(session, started.child, pid, started.outputs);
        Ok(())
    }

    async fn publish(&self, session: Arc<Session>) -> Result<Arc<Session>, Error> {
        let closed = {
            let mut table = lock(&self.table);
            if !table.closed {
                table
                    .sessions
                    .insert(session.id().to_owned(), Arc::clone(&session));
            }
            table.closed
        };
        if !closed {
            return Ok(session);
        }
        // The close ran while the child started and did not see it.
        drop(session.kill());
        session.done().cancelled().await;
        session.stop().await;
        Err(Error::Closed)
    }
}

fn lost() -> ExitPayload {
    ExitPayload {
        code: -1,
        lost: true,
        ..ExitPayload::default()
    }
}

/// Ends a process group a dead daemon left behind. A live leader must match the recorded start
/// time, which guards against a reused pid. A gone leader, killed by the parent-death signal
/// while members it forked lived on, cannot be a reused pid: the kernel keeps a pid that is a
/// group id taken.
fn kill_stale(meta: &Meta) {
    if meta.pid <= 0 || meta.start_ms == 0 {
        return;
    }
    if kira_os::procs::start_ms(meta.pid).is_some_and(|started| started != meta.start_ms) {
        return;
    }
    if let Some(group) = Pid::from_raw(meta.pid)
        && let Err(error) = signal_group(group, Signal::KILL)
    {
        tracing::warn!(error = %error.kind(), "leftover group not killed");
    }
}

/// The exit payload when the newest record is the exit record, gaps aside: recovery writes one
/// behind a corrupt tail, and a power loss can leave that after the exit was synced.
fn journaled_exit(journal: &Journal) -> Option<ExitPayload> {
    for seq in (1..=journal.last_seq()).rev() {
        let record = journal.read(seq).ok()?.next_record().ok()??;
        if record.kind == Kind::Gap {
            continue;
        }
        if record.kind != Kind::Exit || record.seq != seq {
            return None;
        }
        return payload::decode(&record.payload).ok();
    }
    None
}

impl HookSink for Manager {
    fn exists(&self, terminal: &str) -> bool {
        lock(&self.inner.table).sessions.contains_key(terminal)
    }

    fn append_hook(
        &self,
        terminal: &str,
        body: Vec<u8>,
        on_seq: Option<OnSeq>,
    ) -> BoxFuture<'_, Result<u64, HookError>> {
        let session = self.session(terminal);
        async move {
            let session = session.ok_or(HookError::NoSession)?;
            session.append_hook(session.id(), body, on_seq).await
        }
        .boxed()
    }
}
