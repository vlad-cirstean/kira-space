//! One window's paging through the history of a repository. Two windows at different depths do not
//! share one.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kira_base::sync;
use kira_git_porcelain::log::{CommitRecord, WalkSpec};
use kira_git_porcelain::store::{PackedChunk, Store};
use kira_svc_gitclient::Call;
use kira_svc_gitclient::logsession::{Deps, LogError, Options, Session};
use kira_wire::codes;
use kira_wire::gitrpc::GraphStatusResult;
use tokio::sync::{Mutex, mpsc};
use tokio_util::sync::CancellationToken;

use crate::entry::RepoEntry;
use crate::error::GitError;
use crate::git::unreadable;

/// Rows of one chunk of a stream.
const CHUNK_ROWS: usize = 500;

/// One slice of the loaded commits.
#[derive(Debug)]
pub struct StreamChunk {
    pub seq: u64,
    pub from: usize,
    pub to: usize,
    /// `git` for rows read for this stream, `cache` for replayed ones.
    pub source: &'static str,
    pub remaining: usize,
    pub exhausted: bool,
    pub packed: PackedChunk,
}

/// Takes the chunks of one stream. The walk stays locked while it is full, so the reader has to
/// drain it without calling the walk; dropping it ends the stream.
pub type ChunkSink = mpsc::Sender<StreamChunk>;

struct State {
    log: Session,
    store: Store,
    /// A boundary row and the dictionary size once the chunks up to it were sent.
    marks: BTreeMap<usize, usize>,
    next_seq: u64,
    /// Rows a reset dropped, which the next stream reads back.
    keep_rows: usize,
    disposed: bool,
}

pub struct Walk {
    entry: Arc<RepoEntry>,
    spec: WalkSpec,
    page_size: usize,
    /// Set without the lock: whoever hears of a ref change must not wait behind a page read.
    stale: AtomicBool,
    /// Ends a stream that waits for its reader, which would keep `dispose` waiting for the lock.
    closing: CancellationToken,
    /// Cancels the history search that runs, if one does.
    search: std::sync::Mutex<CancellationToken>,
    state: Mutex<State>,
}

fn marks() -> BTreeMap<usize, usize> {
    BTreeMap::from([(0, 0)])
}

fn log_error(error: LogError) -> GitError {
    match error {
        LogError::Git(error) => error.into(),
        error @ (LogError::Cancelled | LogError::Gate(_)) => {
            GitError::new(codes::GIT_CANCELLED, error.to_string())
        }
        error => GitError::new(codes::GIT_UNKNOWN, error.to_string()),
    }
}

impl Walk {
    /// `total`, a known commit count, spares the first count. `page_size` 0 is the default.
    pub(crate) fn new(
        entry: Arc<RepoEntry>,
        spec: WalkSpec,
        page_size: usize,
        total: Option<usize>,
    ) -> Arc<Self> {
        let state = State {
            log: session(&entry, &spec, page_size, total),
            store: Store::new(),
            marks: marks(),
            next_seq: 0,
            keep_rows: 0,
            disposed: false,
        };
        Arc::new(Self {
            entry,
            spec,
            page_size,
            stale: AtomicBool::new(false),
            closing: CancellationToken::new(),
            search: std::sync::Mutex::default(),
            state: Mutex::new(state),
        })
    }

    /// The revisions this walk was built over.
    pub fn spec(&self) -> &WalkSpec {
        &self.spec
    }

    /// The next use starts the walk again: the refs moved, or the window asked to.
    pub fn mark_stale(&self) {
        self.stale.store(true, Ordering::SeqCst);
    }

    /// Stops the walk's git and refuses later use.
    /// Returns once the walk is disposed of: a reader that still waits to pass a chunk on gives up.
    pub async fn disposed(&self) {
        self.closing.cancelled().await;
    }

    pub async fn dispose(&self) {
        self.closing.cancel();
        let mut state = self.state.lock().await;
        state.disposed = true;
        self.cancel_search();
        state.log.close().await;
    }

    async fn reset(&self, state: &mut State) {
        self.cancel_search();
        state.log.close().await;
        state.keep_rows = state.keep_rows.max(state.store.row_count());
        state.store = Store::new();
        state.marks = marks();
        state.next_seq = 0;
        self.stale.store(false, Ordering::SeqCst);
        state.log = session(&self.entry, &self.spec, self.page_size, None);
    }

    /// The state, started again if it went stale.
    async fn fresh(&self) -> Result<tokio::sync::MutexGuard<'_, State>, GitError> {
        let mut state = self.state.lock().await;
        if state.disposed {
            return Err(GitError::not_held());
        }
        if self.stale.swap(false, Ordering::SeqCst) {
            self.reset(&mut state).await;
        }
        Ok(state)
    }

    pub(crate) fn entry(&self) -> &Arc<RepoEntry> {
        &self.entry
    }

    fn cancel_search(&self) {
        sync::lock(&self.search).cancel();
    }

    /// The token of a new search, after whatever started the walk again.
    pub(crate) async fn supersede_search(&self) -> Result<CancellationToken, GitError> {
        let _state = self.fresh().await?;
        let mut running = sync::lock(&self.search);
        running.cancel();
        *running = CancellationToken::new();
        Ok(running.clone())
    }

    pub async fn status(&self, call: &Call) -> Result<GraphStatusResult, GitError> {
        let state = self.fresh().await?;
        let remaining = state.log.remaining(call).await.map_err(log_error)?;
        Ok(GraphStatusResult {
            loaded: state.store.row_count() as i64,
            remaining: remaining as i64,
            exhausted: state.log.exhausted().await,
        })
    }

    /// Reads up to `pages` more pages; false when there was nothing left.
    pub async fn load_more(&self, call: &Call, pages: i64) -> Result<bool, GitError> {
        let mut state = self.fresh().await?;
        state.keep_rows = 0;
        if state.log.exhausted().await {
            return Ok(false);
        }
        for _ in 0..pages.max(1) {
            if state.log.exhausted().await {
                break;
            }
            self.read_page(call, &mut state).await?;
        }
        Ok(true)
    }

    /// One page into the store, once more if a resumed walk found the refs moved.
    async fn read_page(&self, call: &Call, state: &mut State) -> Result<(), GitError> {
        for _ in 0..2 {
            let mut broken = None;
            let store = &mut state.store;
            let mut sink = |record: CommitRecord| {
                if broken.is_none() {
                    broken = store.append(&record).err();
                }
            };
            let page = match state.log.read_page(call, &mut sink).await {
                Ok(page) => page,
                Err(error) => {
                    // Only a log that failed for good drops the rows; a cancel keeps them.
                    if state.log.failed().await {
                        self.reset(state).await;
                    }
                    return Err(log_error(error));
                }
            };
            if let Some(error) = broken {
                self.reset(state).await;
                return Err(unreadable(error));
            }
            if !page.stale {
                return Ok(());
            }
            self.reset(state).await;
        }
        Err(GitError::new(
            codes::GIT_UNKNOWN,
            "gitsession: walk: refs kept moving across a reclaimed resume",
        ))
    }

    /// Replays the loaded rows past `resume_through_row`; reads git only when nothing is loaded.
    pub async fn stream(
        &self,
        call: &Call,
        resume_through_row: Option<i64>,
        emit: &ChunkSink,
    ) -> Result<(), GitError> {
        let mut state = self.fresh().await?;
        let keep_rows = std::mem::take(&mut state.keep_rows);
        let cached = state.store.row_count();
        let asked = resume_through_row.map_or(0, |row| usize::try_from(row).unwrap_or(0));
        // Only a boundary that was sent can be resumed from.
        let cursor = Some(asked.min(cached))
            .filter(|row| state.marks.contains_key(row))
            .unwrap_or(0);
        if cached > 0 {
            return self
                .emit_rows(call, &mut state, cursor, "cache", emit)
                .await;
        }
        if state.log.exhausted().await {
            return Ok(());
        }
        loop {
            self.read_page(call, &mut state).await?;
            if state.store.row_count() >= keep_rows || state.log.exhausted().await {
                break;
            }
        }
        // A walk with no commit sends no chunk: an empty one would read as a restart.
        self.emit_rows(call, &mut state, cursor, "git", emit).await
    }

    async fn emit_rows(
        &self,
        call: &Call,
        state: &mut State,
        mut cursor: usize,
        source: &'static str,
        emit: &ChunkSink,
    ) -> Result<(), GitError> {
        let rows = state.store.row_count();
        let mut dictionary = state.marks.get(&cursor).copied().unwrap_or(0);
        while cursor < rows {
            let to = (cursor + CHUNK_ROWS).min(rows);
            let packed = state.store.pack_slice(cursor, to, dictionary);
            let remaining = state.log.remaining(call).await.map_err(log_error)?;
            dictionary += packed.dictionary.len();
            let chunk = StreamChunk {
                seq: state.next_seq,
                from: cursor,
                to,
                source,
                remaining,
                exhausted: to == rows && state.log.exhausted().await,
                packed,
            };
            state.next_seq += 1;
            let sent = tokio::select! {
                biased;
                () = call.ctx.cancelled() => false,
                () = self.closing.cancelled() => false,
                sent = emit.send(chunk) => sent.is_ok(),
            };
            if !sent {
                return Err(GitError::new(codes::GIT_CANCELLED, "context canceled"));
            }
            state.marks.insert(to, dictionary);
            cursor = to;
        }
        Ok(())
    }
}

fn session(entry: &RepoEntry, spec: &WalkSpec, page_size: usize, total: Option<usize>) -> Session {
    let deps = Deps {
        runner: entry.repo.runner(),
        git: entry.repo.git().to_path_buf(),
        dir: entry.dir().clone(),
        gate: entry.repo.gate(),
    };
    let mut options = Options::new(spec.clone());
    options.page_size = page_size;
    options.total = total;
    Session::new(entry.ctx(), deps, options)
}
