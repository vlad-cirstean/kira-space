//! The two lanes of the log: what runs and what ran, and the handles that change them.

use kira_base::sync::lock;
use std::borrow::Borrow;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use kira_base::clock::{Clock, deadline};
use kira_base::{ids, time};
use kira_service::{Ctx, Emitter};
use kira_wire::channels::{OP_BATCH, OP_UPDATE};
use kira_wire::oplog::{Record, Step};
use tokio::sync::Notify;

use crate::record::{Meta, Origin, category, module, status, trigger};
use crate::redact::{redact_text, tail, truncate_runes};
use crate::writer::{Job, Queue};

/// The bounds of the two lanes; a background row never evicts a foreground one.
pub const FG_CAPACITY: usize = 500;
pub const BG_CAPACITY: usize = 300;

const DEDUPE_WINDOW: Duration = Duration::from_secs(10 * 60);
const FLUSH_INTERVAL: Duration = Duration::from_secs(1);
const PRUNE_EVERY: u64 = 500;
const MAX_STEPS: usize = 64;
const MAX_STDERR_TAIL: usize = 8 << 10;
const MAX_COMMAND_BYTES: usize = 16 << 10;

/// Where changes of records go.
pub trait Sink: Send + Sync + 'static {
    /// A foreground record changed.
    fn update(&self, record: Record);
    /// The last state of each background record that changed, at most once a second.
    fn batch(&self, records: Vec<Record>);
}

impl Sink for Emitter {
    fn update(&self, record: Record) {
        self.emit(OP_UPDATE, record);
    }

    fn batch(&self, records: Vec<Record>) {
        self.emit(OP_BATCH, records);
    }
}

#[derive(Default)]
struct Kept {
    record: Record,
    /// Shown live and never stored (incognito database operations).
    ephemeral: bool,
    command_fixed: bool,
    command: String,
    command_full: bool,
}

/// Lock order: the log's state, then an entry.
type Cell = Arc<Mutex<Kept>>;

type Cancel = Box<dyn FnMut() -> bool + Send>;

#[derive(Default)]
struct State {
    /// Newest first, as `bg`.
    fg: VecDeque<Cell>,
    bg: VecDeque<Cell>,
    cancels: HashMap<String, Cancel>,
    pending: HashMap<String, Record>,
    pending_order: Vec<String>,
    flushing: bool,
    dedupe: HashMap<String, (Cell, Instant)>,
    finished_fg: u64,
}

impl State {
    fn lane(&mut self, background: bool) -> (&mut VecDeque<Cell>, usize) {
        if background {
            (&mut self.bg, BG_CAPACITY)
        } else {
            (&mut self.fg, FG_CAPACITY)
        }
    }

    fn insert_front(&mut self, background: bool, cell: Cell) {
        let (lane, capacity) = self.lane(background);
        lane.push_front(cell);
        lane.truncate(capacity);
    }

    fn find(&self, lane: &VecDeque<Cell>, id: &str) -> Option<Cell> {
        lane.iter().find(|cell| lock(cell).record.id == id).cloned()
    }

    /// The earlier row a repeated background failure folds into.
    fn dedupe(&mut self, cell: &Cell, now: Instant) -> Option<Cell> {
        self.dedupe
            .retain(|_, (_, at)| now.saturating_duration_since(*at) <= DEDUPE_WINDOW);
        let key = {
            let record = &lock(cell).record;
            let error = record.error.as_deref().unwrap_or_default();
            let first = error.split('\n').next().unwrap_or_default();
            format!(
                "{}\0{}\0{}\0{first}",
                record.module, record.repo_root, record.kind
            )
        };
        if let Some((earlier, at)) = self.dedupe.get_mut(&key)
            && !Arc::ptr_eq(earlier, cell)
            && self.bg.iter().any(|other| Arc::ptr_eq(other, earlier))
        {
            *at = now;
            return Some(earlier.clone());
        }
        self.dedupe.insert(key, (cell.clone(), now));
        None
    }

    fn clear_cancel(&mut self, record: &mut Record) -> bool {
        let cleared = self.cancels.remove(&record.id).is_some();
        if cleared {
            record.cancellable = false;
        }
        cleared
    }
}

struct Shared {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    sink: OnceLock<Box<dyn Sink>>,
    queue: Queue,
    /// Wakes the flush task when the first background change waits.
    wake: Notify,
}

/// The operation log. Cheap to clone. No lock is held over an await or an emit.
#[derive(Clone)]
pub struct Log(Arc<Shared>);

impl Log {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self(Arc::new(Shared {
            clock,
            state: Mutex::default(),
            sink: OnceLock::new(),
            queue: Queue::new(),
            wake: Notify::new(),
        }))
    }

    /// Sends changes to `sink`; the first one given stays.
    pub fn attach(&self, sink: impl Sink) {
        self.0.sink.get_or_init(|| Box::new(sink));
    }

    pub(crate) fn queue(&self) -> &Queue {
        &self.0.queue
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.0.clock.as_ref()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.0.state)
    }

    fn now(&self) -> String {
        time::iso(self.0.clock.now().timestamp())
    }

    /// Fills the lanes from stored rows, newest first; before any operation starts.
    pub(crate) fn seed(&self, records: Vec<Record>) {
        let mut state = self.state();
        for record in records {
            let (lane, capacity) = state.lane(record.background);
            if lane.len() < capacity {
                lane.push_back(Arc::new(Mutex::new(Kept {
                    record,
                    ..Kept::default()
                })));
            }
        }
    }

    pub fn start(&self, origin: &Origin, meta: Meta) -> Op {
        self.start_under(origin, None, meta)
    }

    /// [`Log::start`] of an operation run as part of `parent`.
    pub fn start_under(&self, origin: &Origin, parent: Option<&Op>, meta: Meta) -> Op {
        self.start_with_id(ids::new_id(), origin, parent, meta)
    }

    /// For an operation whose id its runner already uses.
    pub(crate) fn start_with_id(
        &self,
        id: String,
        origin: &Origin,
        parent: Option<&Op>,
        meta: Meta,
    ) -> Op {
        let or =
            |text: &str, fallback: &str| if text.is_empty() { fallback } else { text }.to_owned();
        let background = meta.background || origin.background;
        let record = Record {
            id: id.clone(),
            started_at: self.now(),
            category: or(&meta.category, category::GIT),
            kind: meta.kind,
            status: status::RUNNING.to_owned(),
            module: or(&origin.module, module::APP),
            trigger: or(&origin.trigger, trigger::AUTO),
            source: or(&meta.source, &origin.label),
            subject: meta.subject,
            repo_root: meta.repo_root,
            repo_name: meta.repo_name,
            task_id: origin.task_id.clone(),
            parent_id: parent.map(|op| op.id.clone()).unwrap_or_default(),
            background,
            repeat: 1,
            ..Record::default()
        };
        let cell = Arc::new(Mutex::new(Kept {
            record: record.clone(),
            ..Kept::default()
        }));
        self.state().insert_front(background, cell.clone());
        self.publish(record, !background, !background);
        Op {
            log: self.clone(),
            cell,
            id,
            started: self.0.clock.instant(),
            background,
        }
    }

    /// An operation that ended as it started.
    pub fn record(&self, origin: &Origin, meta: Meta, status: &str, error: &str) {
        self.start(origin, meta).finish(status, error);
    }

    /// Adds a record clocked elsewhere to the foreground lane; false, unchanged, when the id is
    /// taken.
    pub(crate) fn admit(&self, record: Record, persist: bool) -> bool {
        {
            let mut state = self.state();
            if state.find(&state.fg, &record.id).is_some() {
                return false;
            }
            state.insert_front(
                false,
                Arc::new(Mutex::new(Kept {
                    record: record.clone(),
                    ephemeral: !persist,
                    ..Kept::default()
                })),
            );
        }
        self.publish(record, true, persist);
        true
    }

    /// Applies `change` to the foreground record `id`, then publishes and stores it; false when the
    /// record is gone.
    pub(crate) fn settle(&self, id: &str, change: impl FnOnce(&mut Record)) -> bool {
        let (record, persist) = {
            let mut state = self.state();
            let Some(cell) = state.find(&state.fg, id) else {
                return false;
            };
            state.finished_fg += 1;
            let mut entry = lock(&cell);
            change(&mut entry.record);
            (entry.record.clone(), !entry.ephemeral)
        };
        self.publish(record, true, persist);
        true
    }

    /// Shows a record the log does not keep.
    pub(crate) fn announce(&self, record: Record) {
        if let Some(sink) = self.0.sink.get() {
            sink.update(record);
        }
    }

    /// Up to `limit` foreground and `limit` background records, newest first.
    pub fn recent(&self, limit: usize) -> Vec<Record> {
        let state = self.state();
        let snapshot = |lane: &VecDeque<Cell>| {
            lane.iter()
                .take(limit)
                .map(|cell| lock(cell).record.clone())
                .collect::<Vec<_>>()
        };
        let mut fg = snapshot(&state.fg).into_iter().peekable();
        let mut bg = snapshot(&state.bg).into_iter().peekable();
        let mut out = Vec::new();
        loop {
            let take_fg = match (fg.peek(), bg.peek()) {
                (Some(a), Some(b)) => a.started_at >= b.started_at,
                (a, _) => a.is_some(),
            };
            match if take_fg { fg.next() } else { bg.next() } {
                Some(record) => out.push(record),
                None => break out,
            }
        }
    }

    pub fn lookup(&self, id: &str) -> Option<Record> {
        let state = self.state();
        state
            .find(&state.fg, id)
            .or_else(|| state.find(&state.bg, id))
            .map(|cell| lock(&cell).record.clone())
    }

    /// Runs the registered cancel function under the log's lock, so a cleared one never runs. A
    /// cancel function must not block or call the log.
    pub fn cancel(&self, id: &str) -> bool {
        self.state().cancels.get_mut(id).is_some_and(|run| run())
    }

    fn publish(&self, record: Record, foreground: bool, persist: bool) {
        if persist {
            self.0
                .queue
                .submit(Job::Upsert(Box::new(record.clone())), self.clock());
        }
        if !foreground {
            self.queue_batch(record);
        } else if let Some(sink) = self.0.sink.get() {
            sink.update(record);
        }
    }

    fn queue_batch(&self, record: Record) {
        let mut state = self.state();
        if !state.pending.contains_key(&record.id) {
            state.pending_order.push(record.id.clone());
        }
        state.pending.insert(record.id.clone(), record);
        if !state.flushing {
            state.flushing = true;
            self.0.wake.notify_one();
        }
    }

    fn flush(&self) {
        let records: Vec<Record> = {
            let mut state = self.state();
            let order = std::mem::take(&mut state.pending_order);
            let mut pending = std::mem::take(&mut state.pending);
            state.flushing = false;
            order.iter().filter_map(|id| pending.remove(id)).collect()
        };
        if !records.is_empty()
            && let Some(sink) = self.0.sink.get()
        {
            sink.batch(records);
        }
    }

    /// The flush task: a second after the first waiting change, sends what waits.
    pub(crate) async fn run_flush(self, ctx: Ctx) {
        loop {
            tokio::select! {
                () = ctx.cancelled() => return,
                () = self.0.wake.notified() => {}
            }
            tokio::select! {
                () = ctx.cancelled() => return,
                () = tokio::time::sleep_until(deadline(FLUSH_INTERVAL)) => {}
            }
            self.flush();
        }
    }
}

/// The end of a step's stderr, as much as a record keeps.
pub fn stderr_tail(stderr: &str) -> String {
    tail(stderr, MAX_STDERR_TAIL)
}

/// A handle to one operation. It stays usable after its record left the lane.
pub struct Op {
    log: Log,
    cell: Cell,
    id: String,
    started: Instant,
    background: bool,
}

impl Op {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Fixes the displayed command (session and MCP operations).
    pub fn set_command(&self, command: &str) {
        let record = {
            let _state = self.log.state();
            let mut entry = lock(&self.cell);
            entry.command_fixed = true;
            entry.record.command = Some(truncate_runes(command, MAX_COMMAND_BYTES));
            entry.record.clone()
        };
        self.log.publish(record, !self.background, false);
    }

    /// Makes the operation cancellable. `cancel` runs under the log's lock.
    pub fn set_cancel(&self, cancel: impl FnMut() -> bool + Send + 'static) {
        let record = {
            let mut state = self.log.state();
            let mut entry = lock(&self.cell);
            if entry.record.status != status::RUNNING {
                return;
            }
            state.cancels.insert(self.id.clone(), Box::new(cancel));
            entry.record.cancellable = true;
            entry.record.clone()
        };
        self.log.publish(record, !self.background, false);
    }

    /// Unregisters the cancel function; call it before releasing what it stops.
    pub fn clear_cancel(&self) {
        let record = {
            let mut state = self.log.state();
            let mut entry = lock(&self.cell);
            if !state.clear_cancel(&mut entry.record) {
                return;
            }
            entry.record.clone()
        };
        self.log.publish(record, !self.background, false);
    }

    /// Records the outcome, ignoring later calls; a failing step's stderr tail joins `error`.
    pub fn finish(&self, outcome: &str, error: &str) {
        let now = self.log.0.clock.instant();
        let mut state = self.log.state();
        {
            let mut entry = lock(&self.cell);
            let record = &mut entry.record;
            if record.status != status::RUNNING {
                return;
            }
            state.clear_cancel(record);
            record.duration_ms = Some(millis(now, self.started));
            record.status = outcome.to_owned();
            for step in &mut record.steps {
                if step.status == status::RUNNING {
                    step.status = status::CANCELLED.to_owned();
                }
            }
            let mut message = redact_text(error);
            if outcome == status::ERROR
                && let Some(stderr) = last_failed_stderr(&record.steps)
                && !message.contains(stderr)
            {
                if !message.is_empty() {
                    message.push_str("\n\n");
                }
                message.push_str(stderr);
            }
            if !message.is_empty() {
                record.error = Some(message);
            }
        }

        let mut persist = !self.background;
        if self.background && outcome == status::ERROR {
            if let Some(earlier) = state.dedupe(&self.cell, now) {
                let record = {
                    let mut entry = lock(&earlier);
                    entry.record.repeat += 1;
                    entry.record.clone()
                };
                state.bg.retain(|cell| !Arc::ptr_eq(cell, &self.cell));
                state.pending.remove(&self.id);
                drop(state);
                self.log.publish(record, false, true);
                return;
            }
            persist = true;
        } else if !self.background {
            state.finished_fg += 1;
        }
        let prune = !self.background && state.finished_fg.is_multiple_of(PRUNE_EVERY);
        let record = lock(&self.cell).record.clone();
        drop(state);
        self.log.publish(record, !self.background, persist);
        if prune {
            self.log.queue().submit(Job::Prune, self.log.clock());
        }
    }

    /// Records a git spawn as a step of the operation; `None` once it finished. `argv` is already
    /// redacted.
    pub fn begin_step(&self, argv: &[String], read_only: bool) -> Option<StepRef<&Op>> {
        self.open_step(argv, read_only)
            .map(|step| StepRef::new(self, step))
    }

    /// [`Op::begin_step`] for a step that outlives the borrow: a process that still runs.
    pub fn begin_step_shared(self: Arc<Self>, argv: &[String], read_only: bool) -> Option<StepRef> {
        self.open_step(argv, read_only)
            .map(|step| StepRef::new(self, step))
    }

    fn open_step(&self, argv: &[String], read_only: bool) -> Option<OpenStep> {
        let rendered = render_command(argv);
        let mut index = None;
        let record = {
            let _state = self.log.state();
            let mut entry = lock(&self.cell);
            if entry.record.status != status::RUNNING {
                return None;
            }
            if entry.record.steps.len() < MAX_STEPS {
                index = Some(entry.record.steps.len());
                entry.record.steps.push(Step {
                    argv: rendered.clone(),
                    read_only,
                    status: status::RUNNING.to_owned(),
                    ..Step::default()
                });
            } else {
                entry.record.steps_dropped += 1;
            }
            if !read_only && !entry.command_fixed && !entry.command_full {
                if !entry.command.is_empty() {
                    entry.command.push_str(" && ");
                }
                entry.command.push_str(&rendered);
                if entry.command.len() > MAX_COMMAND_BYTES {
                    entry.command = truncate_runes(&entry.command, MAX_COMMAND_BYTES);
                    entry.command_full = true;
                }
                entry.record.command = Some(entry.command.clone());
            }
            (!read_only).then(|| entry.record.clone())
        };
        if let Some(record) = record {
            self.log.publish(record, !self.background, false);
        }
        Some(OpenStep {
            index,
            started: self.log.0.clock.instant(),
            write: !read_only,
        })
    }
}

struct OpenStep {
    index: Option<usize>,
    started: Instant,
    write: bool,
}

/// A running step. One past the step cap is only counted.
pub struct StepRef<O = Arc<Op>> {
    op: O,
    index: Option<usize>,
    started: Instant,
    write: bool,
}

impl<O: Borrow<Op>> StepRef<O> {
    fn new(op: O, step: OpenStep) -> Self {
        Self {
            op,
            index: step.index,
            started: step.started,
            write: step.write,
        }
    }

    pub fn end(&self, outcome: &str, exit_code: Option<i64>, stderr: &str) {
        let op = self.op.borrow();
        let now = op.log.0.clock.instant();
        let record = {
            let _state = op.log.state();
            let mut entry = lock(&op.cell);
            if let Some(step) = self.index.and_then(|at| entry.record.steps.get_mut(at)) {
                if step.status != status::RUNNING {
                    return;
                }
                step.duration_ms = Some(millis(now, self.started));
                step.status = outcome.to_owned();
                step.exit_code = exit_code;
                if outcome == status::ERROR && !stderr.is_empty() {
                    step.stderr = Some(redact_text(&tail(stderr, MAX_STDERR_TAIL)));
                }
            }
            let shown =
                (self.write || outcome == status::ERROR) && entry.record.status == status::RUNNING;
            shown.then(|| entry.record.clone())
        };
        if let Some(record) = record {
            op.log.publish(record, !op.background, false);
        }
    }
}

fn millis(now: Instant, since: Instant) -> i64 {
    i64::try_from(now.saturating_duration_since(since).as_millis()).unwrap_or(i64::MAX)
}

fn last_failed_stderr(steps: &[Step]) -> Option<&str> {
    steps
        .iter()
        .rev()
        .filter(|step| step.status == status::ERROR)
        .find_map(|step| step.stderr.as_deref())
}

/// The command line shown for a git run. `argv` is already redacted.
pub fn render_command(argv: &[String]) -> String {
    let mut out = String::from("git");
    for arg in argv {
        out.push(' ');
        let safe = !arg.is_empty()
            && arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
        if safe {
            out.push_str(arg);
        } else {
            out.push('\'');
            out.push_str(&arg.replace('\'', r"'\''"));
            out.push('\'');
        }
    }
    out
}
