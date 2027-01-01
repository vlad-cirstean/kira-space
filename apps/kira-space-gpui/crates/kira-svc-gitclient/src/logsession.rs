//! The paged `git log` walk. A full page stops reading, so git blocks and holds the position.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kira_git_porcelain::Args;
use kira_git_porcelain::log::{
    CommitRecord, FIELD_COUNT, WalkSpec, log_session_args, log_session_skip_args, parse_log_record,
    walk_args,
};
use kira_git_porcelain::records::{FieldGrouper, RecordSplitter};
use kira_git_porcelain::ref_snapshot::{parse_ref_snapshot, ref_snapshot_args};
use kira_service::Ctx;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::errors::{RunError, checked};
use crate::repo::{Gate, GateCancelled};
use crate::run::{Call, Input, Process, Runner, Spec};

pub const PAGE_SIZE: usize = 5000;
/// A paused `git log` is ended after this long without a page.
pub const IDLE_RECLAIM: Duration = Duration::from_secs(5 * 60);
const CHUNK: usize = 64 << 10;

/// What one walk runs with.
pub struct Deps {
    pub runner: Arc<dyn Runner>,
    pub git: PathBuf,
    pub dir: PathBuf,
    /// The repository's gate: the bounded reads take a place in it.
    pub gate: Arc<Gate>,
}

pub struct Options {
    pub walk: WalkSpec,
    /// 0 is [`PAGE_SIZE`].
    pub page_size: usize,
    /// None never ends a paused walk.
    pub idle_reclaim: Option<Duration>,
    /// Stands in for `rev-list --count`.
    pub total: Option<usize>,
}

impl Options {
    pub fn new(walk: WalkSpec) -> Self {
        Self {
            walk,
            page_size: PAGE_SIZE,
            idle_reclaim: Some(IDLE_RECLAIM),
            total: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub appended: usize,
    pub exhausted: bool,
    /// The refs moved while the process was away, so `--skip` would walk another set: the caller
    /// starts again.
    pub stale: bool,
}

#[derive(Debug)]
pub enum LogError {
    Cancelled,
    Git(RunError),
    Gate(GateCancelled),
    /// Output that broke the walk's position: the session stays failed.
    Failed(String),
    Output(String),
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("context canceled"),
            Self::Git(error) => error.fmt(f),
            Self::Gate(error) => error.fmt(f),
            Self::Failed(text) | Self::Output(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for LogError {}

impl From<RunError> for LogError {
    fn from(error: RunError) -> Self {
        Self::Git(error)
    }
}

impl From<GateCancelled> for LogError {
    fn from(error: GateCancelled) -> Self {
        Self::Gate(error)
    }
}

struct Walking {
    process: Process,
    splitter: RecordSplitter,
    grouper: FieldGrouper,
    args: Args,
}

#[derive(Default)]
struct State {
    walking: Option<Walking>,
    /// Parsed and not yet given: at least one, while there are more, so a page that ends at the
    /// last commit says so.
    pending: VecDeque<CommitRecord>,
    loaded: usize,
    /// Commits taken from the stream, given or pending: where `--skip` resumes.
    read: usize,
    /// Whether the process has drained, not whether the caller saw everything.
    drained: bool,
    /// The refs before the first start.
    base: BTreeMap<String, String>,
    total: Option<usize>,
    failed: Option<String>,
    reclaim: Option<CancellationToken>,
}

impl State {
    fn exhausted(&self) -> bool {
        self.drained && self.pending.is_empty()
    }

    fn disarm(&mut self) {
        if let Some(reclaim) = self.reclaim.take() {
            reclaim.cancel();
        }
    }

    /// Gives `record` to `sink` while the page has room, else keeps it.
    fn give(&mut self, record: CommitRecord, page: &mut PageOf<'_>) {
        if page.appended < page.size {
            (page.sink)(record);
            page.appended += 1;
            self.loaded += 1;
        } else {
            self.pending.push_back(record);
        }
    }

    async fn fail(&mut self, error: impl fmt::Display) -> LogError {
        if let Some(mut walking) = self.walking.take() {
            walking.process.close().await;
        }
        self.drained = false;
        let text = format!("logsession: {error}");
        self.failed = Some(text.clone());
        LogError::Failed(text)
    }
}

/// The page being filled.
struct PageOf<'a> {
    sink: &'a mut (dyn FnMut(CommitRecord) + Send),
    size: usize,
    appended: usize,
}

pub struct Session {
    /// The session's own, so a walk outlives the request that started it.
    ctx: Ctx,
    closed: CancellationToken,
    deps: Deps,
    options: Options,
    state: Arc<Mutex<State>>,
}

impl Session {
    /// Nothing starts before the first page.
    pub fn new(ctx: &Ctx, deps: Deps, mut options: Options) -> Self {
        if options.page_size == 0 {
            options.page_size = PAGE_SIZE;
        }
        let (ctx, closed) = ctx.detached().cancellable();
        Self {
            ctx,
            closed,
            deps,
            options,
            state: Arc::default(),
        }
    }

    /// Gives up to one page of commits to `sink`, in walk order.
    pub async fn read_page(
        &self,
        call: &Call,
        sink: &mut (dyn FnMut(CommitRecord) + Send),
    ) -> Result<Page, LogError> {
        let mut state = self.state.lock().await;
        state.disarm();
        if let Some(text) = &state.failed {
            return Err(LogError::Failed(text.clone()));
        }
        if self.closed.is_cancelled() {
            return Err(LogError::Cancelled);
        }
        if state.exhausted() {
            return Ok(Page {
                exhausted: true,
                ..Page::default()
            });
        }
        // Not after the end: a commit parked in `pending` would walk history again.
        if state.walking.is_none() && !state.drained && !self.resume(call, &mut state).await? {
            return Ok(Page {
                stale: true,
                ..Page::default()
            });
        }
        let mut page = PageOf {
            sink,
            size: self.options.page_size,
            appended: 0,
        };
        while page.appended < page.size {
            let Some(record) = state.pending.pop_front() else {
                break;
            };
            state.give(record, &mut page);
        }
        self.fill(call, &mut state, &mut page).await?;
        if !state.drained {
            self.arm(&mut state);
        }
        Ok(Page {
            appended: page.appended,
            exhausted: state.exhausted(),
            stale: false,
        })
    }

    /// Starts the walk, or resumes one whose process ended; false when the refs moved since.
    async fn resume(&self, call: &Call, state: &mut State) -> Result<bool, LogError> {
        let refs = self.refs(call).await?;
        let args = if state.read == 0 {
            state.base = refs;
            log_session_args(&self.options.walk)
        } else if state.base == refs {
            log_session_skip_args(&self.options.walk, state.read)
        } else {
            return Ok(false);
        };
        let spec = self.spec(args.clone());
        let own = Call::new(self.ctx.clone());
        let process = self
            .deps
            .runner
            .start(&own, &self.deps.git, spec, Input::Closed)
            .await?;
        state.walking = Some(Walking {
            process,
            splitter: RecordSplitter::new(0),
            grouper: FieldGrouper::new(FIELD_COUNT),
            args,
        });
        Ok(true)
    }

    /// Reads until the page is full and one commit waits, or the walk ends.
    async fn fill(
        &self,
        call: &Call,
        state: &mut State,
        page: &mut PageOf<'_>,
    ) -> Result<(), LogError> {
        let mut chunk = vec![0; CHUNK];
        while !state.drained && (page.appended < page.size || state.pending.is_empty()) {
            let Some(walking) = state.walking.as_mut() else {
                break;
            };
            let read = tokio::select! {
                biased;
                () = call.ctx.cancelled() => None,
                () = self.closed.cancelled() => None,
                read = walking.process.read(&mut chunk) => Some(read),
            };
            let read = match read {
                Some(Ok(read)) => read,
                // The process is no longer at a known place: the next page resumes.
                Some(Err(error)) => {
                    state.walking = None;
                    return Err(LogError::Output(format!("logsession: {error}")));
                }
                None => {
                    if let Some(mut walking) = state.walking.take() {
                        walking.process.close().await;
                    }
                    return Err(LogError::Cancelled);
                }
            };
            if read == 0 {
                self.finish(call, state).await?;
                break;
            }
            let fields = match walking.splitter.push(&chunk[..read]) {
                Ok(fields) => fields,
                Err(error) => return Err(state.fail(error).await),
            };
            let records = walking.grouper.push(fields);
            for fields in records {
                match parse_log_record(&fields) {
                    Ok(record) => {
                        state.read += 1;
                        state.give(record, page);
                    }
                    Err(error) => return Err(state.fail(error).await),
                }
            }
        }
        Ok(())
    }

    /// The end of the stream: reaps the process and judges its exit.
    async fn finish(&self, call: &Call, state: &mut State) -> Result<(), LogError> {
        let Some(mut walking) = state.walking.take() else {
            return Ok(());
        };
        let broken = if let Some(rest) = walking.splitter.flush() {
            Some(format!(
                "unterminated trailing field at EOF ({} bytes)",
                rest.len()
            ))
        } else {
            let rest = walking.grouper.flush();
            (!rest.is_empty()).then(|| {
                format!(
                    "unterminated trailing record at EOF ({} fields short of a full record)",
                    rest.len()
                )
            })
        };
        let result = walking.process.wait().await;
        // Git's own failure outranks the partial record it left.
        checked(call, &walking.args, result)?;
        if let Some(broken) = broken {
            return Err(state.fail(broken).await);
        }
        state.drained = true;
        Ok(())
    }

    /// Ends the paused process after the idle time.
    fn arm(&self, state: &mut State) {
        let Some(idle) = self.options.idle_reclaim else {
            return;
        };
        let armed = CancellationToken::new();
        state.reclaim = Some(armed.clone());
        let (shared, ctx) = (self.state.clone(), self.ctx.clone());
        self.ctx.spawn("git log reclaim", async move {
            tokio::select! {
                () = armed.cancelled() => return Ok(()),
                () = ctx.cancelled() => return Ok(()),
                () = tokio::time::sleep(idle) => {}
            }
            let mut state = shared.lock().await;
            // A page may have come while this waited for the lock.
            if !armed.is_cancelled()
                && let Some(mut walking) = state.walking.take()
            {
                walking.process.close().await;
            }
            Ok(())
        });
    }

    fn spec(&self, args: Args) -> Spec {
        Spec {
            dir: Some(self.deps.dir.clone()),
            args,
            read_only: true,
            ..Spec::default()
        }
    }

    /// One bounded read under the gate.
    async fn gated(&self, call: &Call, args: Args) -> Result<Vec<u8>, LogError> {
        let _place = self.deps.gate.read(&call.ctx).await?;
        let spec = self.spec(args.clone());
        let result = self.deps.runner.run(call, &self.deps.git, spec).await;
        Ok(checked(call, &args, result)?.stdout)
    }

    async fn refs(&self, call: &Call) -> Result<BTreeMap<String, String>, LogError> {
        let out = self.gated(call, ref_snapshot_args()).await?;
        parse_ref_snapshot(&out).map_err(|error| LogError::Output(error.to_string()))
    }

    /// Commits not yet given. The total is counted once: a session outliving a ref change is
    /// discarded.
    pub async fn remaining(&self, call: &Call) -> Result<usize, LogError> {
        let mut state = self.state.lock().await;
        let total = match self.options.total.or(state.total) {
            Some(total) => total,
            None => {
                let mut args: Args = vec!["rev-list".into(), "--count".into()];
                args.extend(walk_args(&self.options.walk));
                let out = self.gated(call, args).await?;
                let text = String::from_utf8_lossy(out.trim_ascii()).into_owned();
                let total = text.parse().map_err(|error| {
                    LogError::Output(format!(
                        "logsession: rev-list --count: unparseable output {text:?}: {error}"
                    ))
                })?;
                state.total = Some(total);
                total
            }
        };
        Ok(total.saturating_sub(state.loaded))
    }

    pub async fn loaded(&self) -> usize {
        self.state.lock().await.loaded
    }

    pub async fn exhausted(&self) -> bool {
        self.state.lock().await.exhausted()
    }

    /// Whether the session failed for good, which only then discards the loaded rows.
    pub async fn failed(&self) -> bool {
        self.state.lock().await.failed.is_some()
    }

    /// Stops the process and refuses later pages.
    pub async fn close(&self) {
        self.closed.cancel();
        let mut state = self.state.lock().await;
        state.disarm();
        if let Some(mut walking) = state.walking.take() {
            walking.process.close().await;
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Ends the reclaim task, whose share of the state then goes, and the process with it.
        self.closed.cancel();
    }
}
