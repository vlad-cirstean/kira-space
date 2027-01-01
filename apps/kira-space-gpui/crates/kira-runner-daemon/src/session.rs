//! One agent session: its journal thread, group commit, input queue and controls.
//!
//! Every append runs on the session's own thread in the order the jobs were queued, so journal
//! order equals tail order, a hook queued behind output on a full disk lands before the exit
//! record, and nothing lands after that record. A full disk blocks that thread only.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use backon::{BackoffBuilder as _, ExponentialBuilder};
use kira_base::sync::lock;
use kira_process::pty::Resizer;
use kira_process::{Pid, Signal, signal_group};
use kira_runner_journal::{Cancel, Error as JournalError, Kind, Record, Session as Journal};
use kira_runner_proto::message::{META_RESIZE, SessionInfo, Tag};
use kira_runner_proto::payload::{self, ExitPayload, HookPayload, MAX_HOOK_BODY, MetaPayload};
use tokio::io::{AsyncWrite, AsyncWriteExt as _};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::error::Error;
use crate::meta::Meta;
use crate::runtime::{self, Spawner};
use crate::sink::{HookError, OnSeq};
use crate::tail::Tail;

/// Appends waiting for the journal thread. A writer that finds it full waits in arrival order.
const JOB_QUEUE: usize = 4;
/// Input operations held while the child does not read.
const INPUT_QUEUE: usize = 64;
/// The longest pause between failing journal syncs.
const MAX_SYNC_PAUSE: Duration = Duration::from_secs(1);

pub(crate) enum Job {
    Append {
        kind: Kind,
        payload: Vec<u8>,
        on_seq: Option<OnSeq>,
        /// None for a child's output, which its pump only queues.
        answer: Option<oneshot::Sender<Result<u64, AppendError>>>,
    },
    /// Answered once every job queued before it is done.
    Settle(oneshot::Sender<()>),
    /// The last job: the thread ends after it.
    Exit(ExitPayload),
    /// Ends the thread of a session whose child never started.
    Stop,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum AppendError {
    /// The exit record is in, or the session is closing.
    Ended,
    Journal,
}

struct InputOp {
    data: Vec<u8>,
    eof: bool,
}

pub(crate) struct State {
    pub(crate) tail: Tail,
    /// The number of the newest appended record.
    pub(crate) last: u64,
    /// The newest number on disk; attach streams deliver only up to it.
    pub(crate) durable: u64,
    pub(crate) acked: u64,
    /// The one live attach stream; a newer one cancels it.
    pub(crate) attached: Option<(u64, CancellationToken)>,
    pub(crate) attaches: u64,
    /// The newest attach accepted from a named client, and its link generation.
    pub(crate) seen_owner: String,
    pub(crate) seen_gen: u64,
    pub(crate) exit: Option<ExitPayload>,
    pid: Option<Pid>,
}

/// All methods are safe to call from several tasks.
pub struct Session {
    id: String,
    mode: String,
    digest: String,
    tag: Tag,
    /// When the child started, 0 when unknown.
    start_ms: AtomicI64,
    dir: PathBuf,
    config: Arc<Config>,
    spawner: Spawner,
    pub(crate) journal: Arc<Journal>,
    /// Ends the appends that wait on a full disk.
    pub(crate) cancel: Cancel,
    paused: Arc<AtomicBool>,
    /// An append of the child's output failed: its pumps stop.
    output_lost: AtomicBool,
    pub(crate) state: Mutex<State>,
    meta: Mutex<Meta>,
    /// Told when the durable mark or the exit changes.
    pub(crate) changed: watch::Sender<()>,
    flush: Notify,
    flush_stop: CancellationToken,
    flushed: CancellationToken,
    jobs: Mutex<Option<mpsc::Sender<Job>>>,
    input: Mutex<Option<mpsc::Sender<InputOp>>>,
    resizer: Mutex<Option<Resizer>>,
    /// The terminal's input was closed: its output is let go too, which hangs it up.
    pub(crate) hangup: CancellationToken,
    done: CancellationToken,
}

pub(crate) struct Opened {
    pub(crate) id: String,
    pub(crate) dir: PathBuf,
    pub(crate) config: Arc<Config>,
    pub(crate) spawner: Spawner,
    pub(crate) journal: Journal,
    pub(crate) cancel: Cancel,
    pub(crate) paused: Arc<AtomicBool>,
    pub(crate) meta: Meta,
}

impl Session {
    /// A session over an open journal, with no thread yet: nothing can be appended through jobs.
    pub(crate) fn new(opened: Opened) -> Arc<Self> {
        let last = opened.journal.last_seq();
        Arc::new(Self {
            id: opened.id,
            mode: opened.meta.mode.clone(),
            digest: opened.meta.digest.clone(),
            tag: opened.meta.tag.clone(),
            start_ms: AtomicI64::new(opened.meta.start_ms),
            dir: opened.dir,
            state: Mutex::new(State {
                tail: Tail::new(opened.config.tail_bytes),
                last,
                durable: last,
                acked: 0,
                attached: None,
                attaches: 0,
                seen_owner: String::new(),
                seen_gen: 0,
                exit: None,
                pid: None,
            }),
            config: opened.config,
            spawner: opened.spawner,
            journal: Arc::new(opened.journal),
            cancel: opened.cancel,
            paused: opened.paused,
            output_lost: AtomicBool::new(false),
            meta: Mutex::new(opened.meta),
            changed: watch::Sender::new(()),
            flush: Notify::new(),
            flush_stop: CancellationToken::new(),
            flushed: CancellationToken::new(),
            jobs: Mutex::new(None),
            input: Mutex::new(None),
            resizer: Mutex::new(None),
            hangup: CancellationToken::new(),
            done: CancellationToken::new(),
        })
    }

    /// Starts the journal thread and the group commit.
    pub(crate) fn run(self: &Arc<Self>) -> std::io::Result<()> {
        let (jobs, mut queue) = mpsc::channel(JOB_QUEUE);
        let session = Arc::clone(self);
        // Without a thread there is no group commit to wait for at the stop.
        let unstarted = self.flushed.clone().drop_guard();
        runtime::thread("runner-journal", move || {
            while let Some(job) = queue.blocking_recv() {
                match job {
                    Job::Append {
                        kind,
                        payload,
                        on_seq,
                        answer,
                    } => {
                        let written = session.record(kind, payload, on_seq);
                        match answer {
                            Some(answer) => drop(answer.send(written)),
                            None if written.is_err() => {
                                session.output_lost.store(true, Ordering::Relaxed);
                            }
                            None => {}
                        }
                    }
                    Job::Settle(answer) => drop(answer.send(())),
                    Job::Exit(exit) => {
                        session.end(exit);
                        break;
                    }
                    Job::Stop => break,
                }
            }
        })?;
        unstarted.disarm();
        *lock(&self.jobs) = Some(jobs);
        let session = Arc::clone(self);
        self.spawner.spawn(async move { session.commit().await });
        Ok(())
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn digest(&self) -> &str {
        &self.digest
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn spawner(&self) -> &Spawner {
        &self.spawner
    }

    /// Cancelled once the child ended and its exit record is journaled.
    pub fn done(&self) -> &CancellationToken {
        &self.done
    }

    /// The running child's pid.
    pub fn pid(&self) -> Option<Pid> {
        lock(&self.state).pid
    }

    pub fn is_running(&self) -> bool {
        lock(&self.state).exit.is_none()
    }

    pub fn last_seq(&self) -> u64 {
        lock(&self.state).last
    }

    pub fn info(&self) -> SessionInfo {
        let state = lock(&self.state);
        SessionInfo {
            session: self.id.clone(),
            mode: self.mode.clone(),
            running: state.exit.is_none(),
            last_seq: state.last,
            acked: state.acked,
            paused: self.paused.load(Ordering::Relaxed),
            exit: state.exit.clone(),
            tag: self.tag.clone(),
            pid: state
                .pid
                .map_or(0, |pid| i64::from(pid.as_raw_nonzero().get())),
            start_ms: self.start_ms.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn now(&self) -> i64 {
        self.config.clock.now().timestamp().as_millisecond()
    }

    /// Runs on the journal thread. Blocks while the disk is full, so the writer stops reading its
    /// child and nothing is lost.
    fn record(
        &self,
        kind: Kind,
        payload: Vec<u8>,
        on_seq: Option<OnSeq>,
    ) -> Result<u64, AppendError> {
        let (seq, result) = match self.journal.append_wait(kind, &payload, &self.cancel) {
            Ok(seq) => (seq, Ok(seq)),
            // Written under `seq`, so it is published; it is not delivered before a sync.
            Err(JournalError::NotDurable { seq, .. }) => (seq, Err(AppendError::Journal)),
            Err(error) => {
                self.warn("journal append failed", &error);
                return Err(AppendError::Journal);
            }
        };
        if let Some(on_seq) = on_seq {
            on_seq(seq);
        }
        {
            let mut state = lock(&self.state);
            let last = state.last;
            state.tail.push(Record { kind, seq, payload }, last);
            state.last = seq;
        }
        self.flush.notify_one();
        result
    }

    /// Runs on the journal thread: the exit record, then the published exit.
    fn end(&self, exit: ExitPayload) {
        match payload::encode(&exit) {
            Ok(bytes) => drop(self.record(Kind::Exit, bytes, None)),
            Err(_) => tracing::warn!(session = %self.id, "exit record not encoded"),
        }
        self.mark_exited(exit);
        self.done.cancel();
    }

    pub(crate) fn mark_exited(&self, exit: ExitPayload) {
        {
            let mut state = lock(&self.state);
            state.exit = Some(exit.clone());
            state.pid = None;
        }
        self.changed.send_replace(());
        self.flush.notify_one();
        self.write_meta(|meta| {
            meta.exited = true;
            meta.exit = Some(exit);
        });
    }

    /// A session opened from disk has ended already.
    pub(crate) fn opened_ended(&self, exit: ExitPayload) {
        self.mark_exited(exit);
        self.flushed.cancel();
        self.done.cancel();
    }

    fn write_meta(&self, change: impl FnOnce(&mut Meta)) {
        let mut meta = lock(&self.meta);
        change(&mut meta);
        if let Err(error) = meta.write(&self.dir) {
            tracing::warn!(session = %self.id, error = %error.kind(), "session meta not written");
        }
    }

    pub(crate) fn save_meta(&self) -> std::io::Result<()> {
        lock(&self.meta).write(&self.dir)
    }

    /// Publishes the running child and notes it for a later daemon.
    pub(crate) async fn started(self: &Arc<Self>, pid: Pid, resizer: Option<Resizer>) {
        let raw = pid.as_raw_nonzero().get();
        let start_ms = kira_os::procs::start_ms(raw).unwrap_or(0);
        self.start_ms.store(start_ms, Ordering::Relaxed);
        lock(&self.state).pid = Some(pid);
        *lock(&self.resizer) = resizer;
        let session = Arc::clone(self);
        let noted = move || {
            session.write_meta(|meta| {
                meta.pid = raw;
                meta.start_ms = start_ms;
            })
        };
        // A failure is logged there, and the session runs on.
        drop(self.spawner.blocking(noted).await);
    }

    fn warn(&self, what: &'static str, error: &JournalError) {
        match error {
            JournalError::Cancelled => tracing::info!(session = %self.id, "{what}: cancelled"),
            JournalError::Io(cause) => {
                tracing::warn!(session = %self.id, error = %cause.kind(), "{what}");
            }
            _ => tracing::warn!(session = %self.id, "{what}"),
        }
    }

    /// The group commit: syncs the journal, then raises the durable mark, so a client never holds
    /// a record that a daemon crash could un-write and whose number a later record would reuse.
    async fn commit(self: Arc<Self>) {
        let _flushed = self.flushed.clone().drop_guard();
        let stop = self.spawner.token().clone();
        let mut failing = None;
        loop {
            tokio::select! {
                () = self.flush.notified() => {}
                () = self.flush_stop.cancelled() => break,
                () = stop.cancelled() => break,
            }
            let target = lock(&self.state).last;
            let journal = Arc::clone(&self.journal);
            let synced = self.spawner.blocking(move || journal.sync()).await;
            if matches!(synced, Ok(Ok(()))) {
                if failing.take().is_some() {
                    tracing::info!(session = %self.id, "journal sync recovered");
                }
                let mut state = lock(&self.state);
                state.durable = state.durable.max(target);
                drop(state);
                self.changed.send_replace(());
            } else {
                // A lasting error would log at every pause: warn on the change only.
                failing.get_or_insert_with(|| {
                    tracing::warn!(session = %self.id, "journal sync failed");
                    ExponentialBuilder::new()
                        .with_min_delay(self.config.flush_gap * 2)
                        .with_max_delay(MAX_SYNC_PAUSE)
                        .with_factor(2.0)
                        .without_max_times()
                        .build()
                });
                self.flush.notify_one();
            }
            let pause = match failing.as_mut() {
                Some(waits) => waits.next().unwrap_or(MAX_SYNC_PAUSE),
                None => self.config.flush_gap,
            };
            tokio::select! {
                () = tokio::time::sleep(pause) => {}
                () = self.flush_stop.cancelled() => break,
                () = stop.cancelled() => break,
            }
        }
    }

    fn jobs(&self) -> Option<mpsc::Sender<Job>> {
        lock(&self.jobs).clone()
    }

    /// Queues a record and waits until the journal thread took it.
    pub(crate) async fn append(
        &self,
        kind: Kind,
        payload: Vec<u8>,
        on_seq: Option<OnSeq>,
    ) -> Result<u64, AppendError> {
        let jobs = self.jobs().ok_or(AppendError::Ended)?;
        let (answer, done) = oneshot::channel();
        let job = Job::Append {
            kind,
            payload,
            on_seq,
            answer: Some(answer),
        };
        jobs.send(job).await.map_err(|_| AppendError::Ended)?;
        done.await.map_err(|_| AppendError::Ended)?
    }

    /// Queues a record of the child's output. It waits while the queue is full, so a pump stops
    /// reading its child behind a full disk. False once output can no longer be journaled.
    pub(crate) async fn push_output(&self, kind: Kind, payload: Vec<u8>) -> bool {
        if self.output_lost.load(Ordering::Relaxed) {
            return false;
        }
        let Some(jobs) = self.jobs() else {
            return false;
        };
        let job = Job::Append {
            kind,
            payload,
            on_seq: None,
            answer: None,
        };
        jobs.send(job).await.is_ok()
    }

    /// Journals the exit behind everything already queued. It is queued only once the output is
    /// in the journal, so a hook that waits behind output on a full disk still lands before it.
    pub(crate) async fn exit(&self, exit: ExitPayload) {
        // A closed queue means the session is closing.
        let Some(jobs) = self.jobs() else {
            return;
        };
        let (answer, settled) = oneshot::channel();
        if jobs.send(Job::Settle(answer)).await.is_ok() && settled.await.is_ok() {
            drop(jobs.send(Job::Exit(exit)).await);
        }
    }

    /// Journals a hook event and returns once it is on disk, so the agent goes on only after the
    /// event is durable.
    pub(crate) async fn append_hook(
        &self,
        terminal: &str,
        body: Vec<u8>,
        on_seq: Option<OnSeq>,
    ) -> Result<u64, HookError> {
        if body.len() > MAX_HOOK_BODY {
            return Err(HookError::TooLarge);
        }
        if !self.is_running() {
            return Err(HookError::Exited);
        }
        let hook = HookPayload {
            terminal: terminal.to_owned(),
            body,
            at: self.now(),
        };
        let bytes = payload::encode(&hook).map_err(|_| HookError::Journal)?;
        self.append(Kind::Hook, bytes, on_seq)
            .await
            .map_err(|error| match error {
                AppendError::Ended => HookError::Exited,
                AppendError::Journal => HookError::Journal,
            })
    }

    /// Notes the highest number the client applied. Nothing is deleted for it.
    pub fn ack(&self, seq: u64) {
        let mut state = lock(&self.state);
        state.acked = state.acked.max(seq);
    }

    fn running_pid(&self) -> Result<Pid, Error> {
        self.pid().ok_or(Error::Exited)
    }

    /// Takes the writing end of the child's terminal or stdin. A child that stops reading blocks
    /// this task only, never a caller of [`Session::queue_input`].
    pub(crate) fn write_input(
        self: &Arc<Self>,
        stdin: Box<dyn AsyncWrite + Send + Unpin>,
        first: Option<(Vec<u8>, bool)>,
    ) {
        let (ops, mut queue) = mpsc::channel(INPUT_QUEUE);
        if let Some((data, eof)) = first {
            // The queue is empty.
            drop(ops.try_send(InputOp { data, eof }));
        }
        *lock(&self.input) = Some(ops);
        let session = Arc::clone(self);
        let stop = self.spawner.token().clone();
        self.spawner.spawn(async move {
            let mut stdin = Some(stdin);
            let work = async {
                while let Some(op) = queue.recv().await {
                    if !op.data.is_empty() {
                        let written = match stdin.as_mut() {
                            Some(stdin) => stdin.write_all(&op.data).await,
                            None => Err(std::io::ErrorKind::BrokenPipe.into()),
                        };
                        if let Err(error) = written {
                            tracing::info!(session = %session.id, error = %error.kind(), "input not written");
                            continue;
                        }
                    }
                    if op.eof {
                        stdin = None;
                        lock(&session.resizer).take();
                        session.hangup.cancel();
                    }
                }
            };
            tokio::select! {
                () = work => {}
                () = session.done.cancelled() => {}
                () = stop.cancelled() => {}
            }
        });
    }

    /// Hands bytes, and then an optional close of the input, to the writer. A full queue drops
    /// the input and answers [`Error::InputBacklog`].
    pub fn queue_input(&self, data: Vec<u8>, eof: bool) -> Result<(), Error> {
        self.running_pid()?;
        let input = lock(&self.input).clone().ok_or(Error::Exited)?;
        input
            .try_send(InputOp { data, eof })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::InputBacklog,
                mpsc::error::TrySendError::Closed(_) => Error::Exited,
            })
    }

    /// Sets the terminal size and journals it, so a replayed terminal resizes in step.
    pub async fn resize(&self, cols: u16, rows: u16) -> Result<(), Error> {
        self.running_pid()?;
        match lock(&self.resizer).as_ref() {
            Some(resizer) => resizer.resize(cols, rows).map_err(Error::Io)?,
            None if self.hangup.is_cancelled() => return Err(Error::Exited),
            None => return Err(Error::NotPty),
        }
        let meta = MetaPayload {
            op: META_RESIZE.to_owned(),
            cols,
            rows,
            at: self.now(),
            ..MetaPayload::default()
        };
        let bytes = payload::encode(&meta).map_err(|_| Error::Journal)?;
        match self.append(Kind::Meta, bytes, None).await {
            Ok(_) => Ok(()),
            Err(AppendError::Ended) => Err(Error::Exited),
            Err(AppendError::Journal) => Err(Error::Journal),
        }
    }

    /// Signals the child's whole process group.
    pub fn signal(&self, signal: Signal) -> Result<(), Error> {
        signal_group(self.running_pid()?, signal).map_err(Error::Io)
    }

    pub fn kill(&self) -> Result<(), Error> {
        self.signal(Signal::KILL)
    }

    /// Ends the threads and closes the journal; the child has ended or never started.
    pub(crate) async fn stop(&self) {
        self.cancel.cancel();
        let jobs = lock(&self.jobs).take();
        if let Some(jobs) = jobs {
            // A thread that saw the exit is gone already.
            drop(jobs.send(Job::Stop).await);
        }
        self.flush_stop.cancel();
        self.flushed.cancelled().await;
        let journal = Arc::clone(&self.journal);
        if let Ok(Err(error)) = self.spawner.blocking(move || journal.close()).await {
            self.warn("journal not closed", &error);
        }
    }

    /// [`Session::stop`], then deletes the session's folder.
    pub(crate) async fn remove(&self) -> Result<(), Error> {
        self.stop().await;
        let journal = Arc::clone(&self.journal);
        let dir = self.dir.clone();
        self.spawner
            .blocking(move || remove_folder(&journal, &dir))
            .await
            .map_err(|_| Error::Journal)?
    }
}

fn remove_folder(journal: &Journal, dir: &Path) -> Result<(), Error> {
    let meta = Meta::remove(dir);
    journal.remove().map_err(|_| Error::Journal)?;
    meta.map_err(Error::Io)?;
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Error::Io(error)),
        _ => Ok(()),
    }
}
