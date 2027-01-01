//! Routed git operations: queued on disk and handed to the desktop one at a time, in order.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_files::{Perm, Service, WriteOptions};
use kira_runner_client::refuse;
use kira_runner_proto::message::{
    CODE_BAD_REQUEST, CODE_INTERNAL, Message, OP_FAILED, OP_FETCH, OP_OK, OP_PULL, OP_PUSH,
    OP_QUEUED, OP_RUNNING, OpDone, OpInfo, OpList, OpStep, RoutedOp,
};
use kira_runner_proto::{read_frame, write_frame};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::desk::Desk;
use crate::runtime::Spawner;

/// Beside `state.json`, which a stopping daemon deletes; this one stays.
const FILE: &str = "ops.json";
/// Output lines kept per op.
const MAX_LINES: usize = 30;
/// Finished ops kept.
const MAX_KEPT: usize = 50;
const MAX_QUEUED: usize = 200;
const MAX_PATH: usize = 4096;
const STEP_BUFFER: usize = 256;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Entry {
    info: OpInfo,
    request: RoutedOp,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    last: u64,
    ops: Vec<Entry>,
}

/// The `kira-git` still waiting for an op. Dropping `steps` after `end` ends its stream.
struct Waiter {
    steps: mpsc::Sender<String>,
    end: oneshot::Sender<OpDone>,
}

struct Waiting {
    steps: mpsc::Receiver<String>,
    end: oneshot::Receiver<OpDone>,
}

#[derive(Default)]
struct State {
    doc: Doc,
    waiters: HashMap<u64, Waiter>,
}

impl State {
    fn entry(&mut self, id: u64) -> Option<&mut Entry> {
        self.doc.ops.iter_mut().find(|entry| entry.info.op_id == id)
    }

    /// The waiter's last word.
    fn end(&mut self, done: OpDone) {
        if let Some(waiter) = self.waiters.remove(&done.op_id) {
            drop(waiter.end.send(done));
        }
    }

    /// Drops the oldest finished ops past [`MAX_KEPT`].
    fn trim(&mut self) {
        let finished = |entry: &Entry| entry.info.state == OP_OK || entry.info.state == OP_FAILED;
        let mut over = self
            .doc
            .ops
            .iter()
            .filter(|entry| finished(entry))
            .count()
            .saturating_sub(MAX_KEPT);
        self.doc.ops.retain(|entry| {
            let drop = over > 0 && finished(entry);
            over -= usize::from(drop);
            !drop
        });
    }
}

fn queued(id: u64) -> OpDone {
    OpDone {
        op_id: id,
        queued: true,
        ..OpDone::default()
    }
}

/// The queue of one daemon.
pub struct Ops {
    path: PathBuf,
    clock: Arc<dyn Clock>,
    /// How long an op may run on the desktop.
    timeout: Duration,
    state: Mutex<State>,
    wake: Notify,
}

impl Ops {
    /// Reads the queue an earlier daemon left. An op that ran then never ended: it is queued
    /// again. Blocks.
    pub fn open(state: &Path, clock: Arc<dyn Clock>, timeout: Duration) -> io::Result<Self> {
        let path = state.join(FILE);
        let mut doc: Doc = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Doc::default(),
            Err(error) => return Err(error),
        };
        for entry in &mut doc.ops {
            if entry.info.state == OP_RUNNING {
                OP_QUEUED.clone_into(&mut entry.info.state);
            }
        }
        Ok(Self {
            path,
            clock,
            timeout,
            state: Mutex::new(State {
                doc,
                waiters: HashMap::new(),
            }),
            wake: Notify::new(),
        })
    }

    fn now(&self) -> i64 {
        self.clock.now().timestamp().as_millisecond()
    }

    /// Blocks.
    fn write(&self, doc: &Doc) -> io::Result<()> {
        let bytes = serde_json::to_vec(doc)?;
        let options = WriteOptions {
            mode: Some(0o600),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        Service::host_private()
            .write(&self.path, &bytes, &options)
            .map(drop)
            .map_err(io::Error::other)
    }

    /// [`Ops::write`] for a change that stands also when the disk refuses it.
    fn save(&self, doc: &Doc) {
        if let Err(error) = self.write(doc) {
            tracing::warn!(error = %error.kind(), "op queue not saved");
        }
    }

    /// Queues `request`. Offline, nobody waits for it. Blocks.
    fn add(&self, mut request: RoutedOp, offline: bool) -> Result<(u64, Option<Waiting>), String> {
        let mut state = lock(&self.state);
        let waiting = state.doc.ops.iter();
        if waiting
            .filter(|entry| entry.info.state == OP_QUEUED)
            .count()
            >= MAX_QUEUED
        {
            return Err("runner: too many queued ops".into());
        }
        state.doc.last += 1;
        let id = state.doc.last;
        let now = self.now();
        request.op_id = id;
        request.replayed = offline;
        request.queued_ms = now;
        let info = OpInfo {
            op_id: id,
            op: request.op.clone(),
            repo: request.repo.clone(),
            branch: request.branch.clone(),
            state: OP_QUEUED.to_owned(),
            created_ms: now,
            ..OpInfo::default()
        };
        state.doc.ops.push(Entry { info, request });
        if let Err(error) = self.write(&state.doc) {
            state.doc.ops.pop();
            return Err(format!("runner: op queue not saved: {error}"));
        }
        if offline {
            return Ok((id, None));
        }
        let (steps, lines) = mpsc::channel(STEP_BUFFER);
        let (end, ended) = oneshot::channel();
        state.waiters.insert(id, Waiter { steps, end });
        let waiting = Waiting {
            steps: lines,
            end: ended,
        };
        Ok((id, Some(waiting)))
    }

    /// Marks the oldest queued op running. Blocks.
    fn take(&self) -> Option<RoutedOp> {
        let mut state = lock(&self.state);
        let entry = state
            .doc
            .ops
            .iter_mut()
            .find(|entry| entry.info.state == OP_QUEUED)?;
        OP_RUNNING.clone_into(&mut entry.info.state);
        entry.info.lines.clear();
        let request = entry.request.clone();
        self.save(&state.doc);
        Some(request)
    }

    /// Never waits: a stalled reader loses lines, never the end.
    fn step(&self, id: u64, line: String) {
        let mut state = lock(&self.state);
        if let Some(entry) = state.entry(id) {
            entry.info.lines.push(line.clone());
            let over = entry.info.lines.len().saturating_sub(MAX_LINES);
            entry.info.lines.drain(..over);
        }
        if let Some(waiter) = state.waiters.get(&id) {
            drop(waiter.steps.try_send(line));
        }
    }

    /// Blocks.
    fn finish(&self, id: u64, code: i64) {
        let mut state = lock(&self.state);
        let now = self.now();
        if let Some(entry) = state.entry(id) {
            let end = if code == 0 { OP_OK } else { OP_FAILED };
            end.clone_into(&mut entry.info.state);
            entry.info.code = code;
            entry.info.done_ms = now;
        }
        state.trim();
        self.save(&state.doc);
        state.end(OpDone {
            op_id: id,
            code,
            ..OpDone::default()
        });
    }

    /// Puts a running op back, because the link broke before it ended. Blocks.
    fn requeue(&self, id: u64) {
        let mut state = lock(&self.state);
        if let Some(entry) = state.entry(id)
            && entry.info.state == OP_RUNNING
        {
            OP_QUEUED.clone_into(&mut entry.info.state);
            entry.request.replayed = true;
            self.save(&state.doc);
        }
        state.end(queued(id));
    }

    /// Tells every `kira-git` still waiting that its op stays queued.
    fn park(&self) {
        let mut state = lock(&self.state);
        let parked: Vec<u64> = state
            .doc
            .ops
            .iter()
            .filter(|entry| entry.info.state == OP_QUEUED)
            .map(|entry| entry.info.op_id)
            .collect();
        for id in parked {
            state.end(queued(id));
        }
    }

    /// Every op, oldest first.
    pub fn list(&self) -> Vec<OpInfo> {
        let state = lock(&self.state);
        state
            .doc
            .ops
            .iter()
            .map(|entry| entry.info.clone())
            .collect()
    }

    /// Answers an `OpStatus` stream.
    pub async fn status<S>(&self, stream: &mut S)
    where
        S: AsyncWrite + Unpin + ?Sized,
    {
        let list = OpList {
            ops: self.list(),
            ..OpList::default()
        };
        // A peer that is gone needs no answer.
        drop(write_frame(stream, &list.into()).await);
    }

    /// Serves one `kira-git` request: queues the op, then relays its lines until it ends. With no
    /// desktop linked it answers at once that the op is queued.
    pub async fn serve<S>(
        self: &Arc<Self>,
        stream: &mut S,
        request: RoutedOp,
        desk: &Desk,
        spawner: &Spawner,
        stop: &CancellationToken,
    ) where
        S: AsyncWrite + Unpin + ?Sized,
    {
        if let Err(why) = check(&request) {
            drop(refuse(stream, CODE_BAD_REQUEST, why).await);
            return;
        }
        let offline = !desk.is_serving();
        let added = self
            .blocking(spawner, move |ops| ops.add(request, offline))
            .await
            .unwrap_or_else(|| Err("runner: the op was not queued".into()));
        let (id, waiting) = match added {
            Ok(added) => added,
            Err(why) => {
                drop(refuse(stream, CODE_INTERNAL, why).await);
                return;
            }
        };
        let Some(mut waiting) = waiting else {
            drop(write_frame(stream, &queued(id).into()).await);
            return;
        };
        self.wake.notify_one();
        let relayed = async {
            while let Some(line) = waiting.steps.recv().await {
                let step = OpStep {
                    line,
                    ..OpStep::default()
                };
                write_frame(stream, &step.into()).await?;
            }
            if let Ok(done) = waiting.end.await {
                write_frame(stream, &done.into()).await?;
            }
            Ok::<_, kira_runner_proto::ProtoError>(())
        };
        tokio::select! {
            () = stop.cancelled() => {}
            // A write that failed means `kira-git` left; the op goes on.
            relayed = relayed => drop(relayed),
        }
        lock(&self.state).waiters.remove(&id);
    }

    /// Runs `work`, which touches the disk, off the runtime. `None` when it panicked.
    async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        spawner: &Spawner,
        work: impl FnOnce(&Self) -> T + Send + 'static,
    ) -> Option<T> {
        let ops = Arc::clone(self);
        spawner.blocking(move || work(&ops)).await.ok()
    }

    /// Hands queued ops to the desktop whenever one is linked, until the spawner stops.
    pub async fn run(self: Arc<Self>, desk: Desk, spawner: Spawner) {
        let stop = spawner.token().clone();
        let mut linked = desk.changed();
        // A desktop linked before this ran counts as news too.
        linked.mark_changed();
        loop {
            let asked = tokio::select! {
                () = stop.cancelled() => return,
                () = self.wake.notified() => true,
                changed = linked.changed() => match changed {
                    Ok(()) => false,
                    Err(_) => return,
                },
            };
            // A link that only went away parks nobody: the next one may serve them live.
            if asked || desk.is_serving() {
                self.drain(&desk, &spawner, &stop).await;
            }
        }
    }

    async fn drain(self: &Arc<Self>, desk: &Desk, spawner: &Spawner, stop: &CancellationToken) {
        while !stop.is_cancelled() {
            if !desk.is_serving() {
                self.park();
                return;
            }
            let Some(Some(request)) = self.blocking(spawner, Self::take).await else {
                return;
            };
            if !self.hand_over(request, desk, spawner, stop).await {
                return;
            }
        }
    }

    /// Sends one op to the desktop and records what comes back. False when the exchange broke;
    /// the op is then queued again and waits for the next link.
    async fn hand_over(
        self: &Arc<Self>,
        request: RoutedOp,
        desk: &Desk,
        spawner: &Spawner,
        stop: &CancellationToken,
    ) -> bool {
        let id = request.op_id;
        let exchange = async {
            let mut stream = desk.open().ok()?;
            self.exchange(&mut stream, request).await
        };
        let code = tokio::select! {
            () = stop.cancelled() => None,
            code = tokio::time::timeout(self.timeout, exchange) => code.unwrap_or_else(|_| {
                // A desktop that never answers would run the same op first forever: fail it.
                let after = jiff::SignedDuration::try_from(self.timeout).unwrap_or_default();
                self.step(id, format!("runner: no answer from the desktop in {after:#}"));
                Some(1)
            }),
        };
        let done = self
            .blocking(spawner, move |ops| match code {
                Some(code) => ops.finish(id, code),
                None => ops.requeue(id),
            })
            .await;
        code.is_some() && done.is_some()
    }

    /// The op's exit code; `None` when the stream broke first.
    async fn exchange<S>(&self, stream: &mut S, request: RoutedOp) -> Option<i64>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let id = request.op_id;
        write_frame(stream, &request.into()).await.ok()?;
        loop {
            match read_frame(stream).await.ok()? {
                Message::OpStep(step) => self.step(id, step.line),
                Message::OpDone(done) => return Some(done.code),
                Message::Error(error) => {
                    self.step(id, format!("desktop: {}", error.message));
                    return Some(1);
                }
                _ => {}
            }
        }
    }
}

fn is_repo_id(id: &str) -> bool {
    id.len() <= 128
        && id.starts_with(|first: char| first.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        && !id.contains("..")
}

/// No leading `-`, which git would read as an option, and nothing a ref name cannot hold.
fn is_branch(branch: &str) -> bool {
    let refused = |one: char| one <= ' ' || one == '\u{7f}' || "~^:?*[\\".contains(one);
    !branch.starts_with('-') && branch.chars().count() <= 255 && !branch.contains(refused)
}

/// The paths end up in a command line of git's `ext::` transport, which splits on spaces and
/// expands `%`.
fn check(request: &RoutedOp) -> Result<(), String> {
    let op = request.op.as_str();
    if ![OP_PUSH, OP_PULL, OP_FETCH].contains(&op) {
        return Err(format!("kira-git: unknown op {op:?}"));
    }
    if !is_repo_id(&request.repo) {
        return Err(format!("kira-git: bad repo id {:?}", request.repo));
    }
    let paths = [
        ("dir", &request.dir),
        ("git dir", &request.git_dir),
        ("runner", &request.runner),
    ];
    for (name, path) in paths {
        if !Path::new(path).is_absolute()
            || path.len() > MAX_PATH
            || path.contains([' ', '\t', '\r', '\n', '%'])
        {
            return Err(format!(
                "kira-git: {name} {path:?} must be an absolute path without spaces"
            ));
        }
    }
    if !is_branch(&request.branch) {
        return Err(format!("kira-git: bad branch {:?}", request.branch));
    }
    if op != OP_FETCH && request.branch.is_empty() {
        return Err(format!("kira-git: {op} needs a branch"));
    }
    Ok(())
}
