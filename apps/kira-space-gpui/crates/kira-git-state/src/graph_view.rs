//! The shown commit graph of one repository: the walk, the rows' plan and layout, and the loads
//! and refreshes that move it.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, EventEmitter, Subscription, Task};
use kira_core::streams::Streams;
use kira_core::{log, timer::Debounce};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::git;
use kira_query::hub;
use kira_wire::bridge::{
    self, GitGraphLoadMoreArgs, GitGraphRefreshArgs, GitGraphReportFailureArgs, GitGraphStatusArgs,
};
use kira_wire::{channels, gitrpc};

use crate::client::GitWindow;
use crate::graph::{Frontier, LayoutInput, LayoutStore, layout_append, project_layout_input};
use crate::graph_order::GraphOrder;
use crate::graph_stream::{GraphMessage, GraphPlane, credit_message, open_message};
use crate::packed_stream::{Applied, PackedStream, Walk};
use crate::store::CommitStore;

/// On top of the backend's own debounce.
const REFRESH_COALESCE: Duration = Duration::from_millis(250);
/// A storm of ref changes must not walk the graph again and again.
const REFRESH_MIN_GAP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Loading {
    #[default]
    Idle,
    Streaming,
    LoadingMore,
    Refreshing,
}

/// Why the graph could not be read; the view offers to walk it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphFailure {
    pub title: Message,
    /// The backend's own text; `None` for a corrupt stream.
    pub detail: Option<String>,
    /// The failure was also reported to the backend's log.
    pub logged: bool,
}

/// The plan and layout were rebuilt.
pub struct Published;

#[derive(Clone)]
enum Load {
    More(u32),
    All,
    /// Pages until the commit is loaded.
    Until(Rc<str>),
    Refresh,
}

/// How a reveal of one commit ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Revealed {
    Found,
    NotFound,
    Cancelled,
    /// The load failed; the graph holds the failure.
    Failed(String),
}

pub enum RevealStart {
    Done(Revealed),
    /// The history is being paged; a closed channel means the graph was reset.
    Paging(async_channel::Receiver<Revealed>),
}

/// Laying out this many rows with an appended page stays within a frame on the UI thread; past it
/// the work leaves that thread.
const OFF_THREAD_ROWS: u32 = 20_000;

/// The rows the plan on screen was built from, while a newer plan is being built.
struct Shown {
    store: Arc<CommitStore>,
    generation: u64,
}

/// A plan and layout built off the UI thread, with the rows they describe.
struct Built {
    store: Arc<CommitStore>,
    generation: u64,
    order: GraphOrder,
    layout: LayoutStore,
}

fn rows_in(chunk: &crate::store::PackedChunk) -> u32 {
    chunk.to.saturating_sub(chunk.from)
}

pub struct GraphView {
    window: Entity<GitWindow>,
    streams: Entity<Streams<GraphPlane>>,
    repo_id: Option<String>,
    packed: PackedStream,
    layout: LayoutStore,
    order: GraphOrder,
    off_thread_rows: u32,
    shown: Option<Shown>,
    job: Option<Task<()>>,
    /// The rows or the order changed while `job` ran.
    dirty: bool,
    /// The load ended while `job` ran; it turns idle once the rows are laid out.
    idle_wanted: bool,
    /// A reveal's answer, sent once its row is laid out.
    revealed: Option<(async_channel::Sender<Revealed>, Revealed)>,
    loading: Loading,
    failure: Option<GraphFailure>,
    /// Counts failures, so a repeat of a dismissed one is told apart.
    failures: u64,
    auto_refreshing: bool,
    suspended: bool,
    refresh_wanted: bool,
    refreshed_at: Option<std::time::Instant>,
    refresh_timer: Debounce<Self>,
    /// The walk being read; dropping it cancels the walk.
    stream: Option<Task<()>>,
    load: Option<Task<()>>,
    /// The load call in flight; dropping it cancels the call and the load goes on to walk.
    request: Option<Task<()>>,
    reveal_done: Option<async_channel::Sender<Revealed>>,
    _changed: Subscription,
}

impl EventEmitter<Published> for GraphView {}

impl GraphView {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let changed = hub::subscribe(channels::GIT_REPO_CHANGED, cx, move |push, cx| {
            this.update(cx, |this, cx| {
                // A refused event may have been this repository's refs.
                let moved = match &push.payload {
                    Ok(event) => {
                        event.kind == "refsChanged"
                            && this.repo_id.as_deref() == Some(&event.repo_id)
                    }
                    Err(_) => this.repo_id.is_some(),
                };
                if moved {
                    this.schedule_refresh(cx);
                }
            })
            .ok();
        });
        Self {
            window,
            streams: cx.new(|_| Streams::default()),
            repo_id: None,
            packed: PackedStream::default(),
            layout: LayoutStore::default(),
            order: GraphOrder::default(),
            off_thread_rows: OFF_THREAD_ROWS,
            shown: None,
            job: None,
            dirty: false,
            idle_wanted: false,
            revealed: None,
            loading: Loading::Idle,
            failure: None,
            failures: 0,
            auto_refreshing: false,
            suspended: false,
            refresh_wanted: false,
            refreshed_at: None,
            refresh_timer: Debounce::new(REFRESH_COALESCE),
            stream: None,
            load: None,
            request: None,
            reveal_done: None,
            _changed: changed,
        }
    }

    pub fn repo_id(&self) -> Option<&str> {
        self.repo_id.as_deref()
    }

    /// The rows the plan and layout describe.
    pub fn store(&self) -> &CommitStore {
        self.shown
            .as_ref()
            .map_or_else(|| self.packed.store(), |shown| &shown.store)
    }

    pub fn walk(&self) -> &Walk {
        self.packed.walk()
    }

    pub fn generation(&self) -> u64 {
        self.shown
            .as_ref()
            .map_or_else(|| self.packed.generation(), |shown| shown.generation)
    }

    pub fn order(&self) -> &GraphOrder {
        &self.order
    }

    pub fn layout(&self) -> &LayoutStore {
        &self.layout
    }

    pub fn loading(&self) -> Loading {
        self.loading
    }

    pub fn failure(&self) -> Option<&GraphFailure> {
        self.failure.as_ref()
    }

    pub fn failures(&self) -> u64 {
        self.failures
    }

    pub fn auto_refreshing(&self) -> bool {
        self.auto_refreshing
    }

    /// Changes the plan's inputs (tips, collapse, an expanded group) and lays the rows out again.
    pub fn reorder(&mut self, change: impl FnOnce(&mut GraphOrder), cx: &mut Context<Self>) {
        change(&mut self.order);
        self.rebuild(cx);
    }

    /// Walks `repo_id` from the top, keeping the rows shown until the walk covers them.
    pub fn open(&mut self, repo_id: &str, cx: &mut Context<Self>) {
        self.repo_id = Some(repo_id.to_owned());
        let resume = self.store().len();
        self.stream = Some(self.read_walk(resume, cx));
    }

    /// Forgets the repository's rows.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.stream = None;
        self.load = None;
        self.request = None;
        self.reveal_done = None;
        self.loading = Loading::Idle;
        self.failure = None;
        self.repo_id = None;
        self.refresh_wanted = false;
        self.refresh_timer.cancel();
        self.job = None;
        self.shown = None;
        self.dirty = false;
        self.idle_wanted = false;
        self.revealed = None;
        self.packed.reset();
        self.order.reset();
        self.layout.clear();
        cx.emit(Published);
        cx.notify();
    }

    fn read_walk(&mut self, resume: u32, cx: &mut Context<Self>) -> Task<()> {
        let Some(repo_id) = self.repo_id.clone() else {
            return Task::ready(());
        };
        if self.loading == Loading::Idle {
            self.loading = Loading::Streaming;
            cx.notify();
        }
        let ready = self.window.update(cx, |window, cx| window.when_ready(cx));
        let window_key = self.window.read(cx).window_key().to_owned();
        let streams = self.streams.clone();
        let params = gitrpc::GraphStreamParams {
            repo_id,
            resume_through_row: Some(i64::from(resume)),
            range: None,
        };
        cx.spawn(async move |this, cx| {
            let request = match ready.await {
                Ok(()) => streams
                    .update(cx, |streams, cx| {
                        streams.request(|id| open_message(id, &window_key, &params), cx)
                    })
                    .map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let request = match request {
                Ok(request) => request,
                Err(error) => {
                    this.update(cx, |this, cx| this.walk_failed(Some(error), cx))
                        .ok();
                    return;
                }
            };
            let outcome = loop {
                // A stream that closes ends the walk like its own end does.
                let Ok(Some(message)) = request.next().await else {
                    break Ok(());
                };
                match message {
                    GraphMessage::Page(page) => {
                        let walk = Walk {
                            remaining: page.chunk.remaining,
                            exhausted: page.chunk.exhausted,
                            source: page.chunk.source,
                        };
                        // A page appended to a shared store copies it: here, off the UI thread.
                        let incoming = page.rows.as_ref().map_or(0, rows_in);
                        let Ok(shared) = this.update(cx, |this, _| {
                            this.hold(incoming);
                            this.packed.shared_store()
                        }) else {
                            return;
                        };
                        let copy = match &shared {
                            Some(shared) => {
                                let shared = shared.clone();
                                let copy = cx.background_spawn(async move {
                                    let mut copy = (*shared).clone();
                                    copy.reserve(incoming);
                                    Arc::new(copy)
                                });
                                Some(copy.await)
                            }
                            None => None,
                        };
                        let applied = this.update(cx, |this, cx| {
                            if let (Some(of), Some(copy)) = (&shared, copy) {
                                this.packed.adopt(of, copy);
                            }
                            this.apply(walk, page.rows.as_ref(), cx)
                        });
                        match applied {
                            Ok(true) => request.send(credit_message(request.id())),
                            _ => return,
                        }
                    }
                    GraphMessage::End(None) => break Ok(()),
                    GraphMessage::End(Some(error)) => break Err(error.message),
                    GraphMessage::Unreadable(error) => break Err(error),
                }
            };
            this.update(cx, |this, cx| match outcome {
                Ok(()) => this.walk_ended(cx),
                Err(error) => this.walk_failed(Some(error), cx),
            })
            .ok();
        })
    }

    /// False when the walk is given up and the reader must stop.
    fn apply(
        &mut self,
        walk: Walk,
        rows: Option<&crate::store::PackedChunk>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.hold(rows.map_or(0, rows_in));
        match self.packed.apply(walk, rows) {
            Applied::Corrupted => {
                log::warn("graphView", "a page did not fit; walking from row 0", None);
                self.stream = Some(self.read_walk(0, cx));
                false
            }
            Applied::Unrecoverable => {
                self.corrupted(cx);
                false
            }
            Applied::Staged { ready: false } => {
                self.failure = None;
                true
            }
            Applied::Staged { ready: true } | Applied::Live { .. } => {
                self.failure = None;
                self.rebuild(cx);
                true
            }
        }
    }

    fn walk_ended(&mut self, cx: &mut Context<Self>) {
        if self.packed.finish_staging() {
            self.rebuild(cx);
        }
        self.settle(cx);
    }

    fn walk_failed(&mut self, detail: Option<String>, cx: &mut Context<Self>) {
        self.packed.discard_staging();
        self.failures += 1;
        self.failure = Some(GraphFailure {
            title: git::GRAPH_LOAD_FAILED_ERROR,
            detail,
            logged: false,
        });
        self.settle(cx);
    }

    fn corrupted(&mut self, cx: &mut Context<Self>) {
        self.packed.discard_staging();
        self.failures += 1;
        self.failure = Some(GraphFailure {
            title: git::GRAPH_CORRUPTED_ERROR,
            detail: None,
            logged: true,
        });
        if let Some(repo_id) = self.repo_id.clone() {
            let params = gitrpc::GraphReportFailureParams {
                repo_id,
                reason: "corrupted".into(),
            };
            let report = self.window.update(cx, |window, cx| {
                window.call(
                    bridge::GIT_SERVICE_GRAPH_REPORT_FAILURE,
                    move |window_key| GitGraphReportFailureArgs { window_key, params },
                    cx,
                )
            });
            cx.spawn(async move |_, _| {
                if let Err(error) = report.await {
                    log::warn(
                        "graphView",
                        "reporting a corrupt stream failed",
                        Some(&error),
                    );
                }
            })
            .detach();
        }
        self.settle(cx);
    }

    /// Ends the streaming state of a plain walk; a load ends its own.
    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.loading == Loading::Streaming {
            self.set_idle(cx);
        }
        cx.notify();
    }

    fn set_idle(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.idle_wanted = true;
            return;
        }
        if let Some((done, revealed)) = self.revealed.take() {
            done.try_send(revealed).ok();
        }
        self.loading = Loading::Idle;
        // The gap runs from the end of a refresh, however long it took.
        if self.auto_refreshing {
            self.refreshed_at = Some(cx.background_executor().now());
        }
        if std::mem::take(&mut self.refresh_wanted) {
            self.schedule_refresh(cx);
        }
        cx.notify();
    }

    /// Keeps the rows on screen as they are before a change that will be laid out off thread.
    fn hold(&mut self, incoming: u32) {
        let rows = self.packed.store().len().saturating_add(incoming);
        if self.shown.is_none() && rows >= self.off_thread_rows {
            self.shown = Some(Shown {
                store: self.packed.snapshot(),
                generation: self.packed.generation(),
            });
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() {
            self.dirty = true;
            return;
        }
        let pending = self.packed.pending().map_or(0, CommitStore::len);
        self.hold(pending.saturating_sub(self.packed.store().len()));
        self.packed.commit_staged();
        let store = self.packed.snapshot();
        if store.len() < self.off_thread_rows {
            self.shown = None;
            self.order.rebuild(&store);
            self.layout = lay_out(&self.order, &store);
            cx.emit(Published);
            cx.notify();
            return;
        }
        let generation = self.packed.generation();
        let mut order = self.order.clone();
        self.job = Some(cx.spawn(async move |this, cx| {
            let built = cx
                .background_spawn(async move {
                    order.rebuild(&store);
                    let layout = lay_out(&order, &store);
                    Built {
                        store,
                        generation,
                        order,
                        layout,
                    }
                })
                .await;
            this.update(cx, |this, cx| this.publish(built, cx)).ok();
        }));
    }

    fn publish(&mut self, built: Built, cx: &mut Context<Self>) {
        self.job = None;
        self.order.adopt(built.order);
        self.layout = built.layout;
        let dirty = std::mem::take(&mut self.dirty);
        self.shown = dirty.then_some(Shown {
            store: built.store,
            generation: built.generation,
        });
        cx.emit(Published);
        cx.notify();
        if dirty {
            self.rebuild(cx);
        }
        if self.job.is_none() && std::mem::take(&mut self.idle_wanted) {
            self.set_idle(cx);
        }
    }

    pub fn load_more(&mut self, pages: u32, cx: &mut Context<Self>) {
        self.run_load(Load::More(pages), cx);
    }

    pub fn load_all(&mut self, cx: &mut Context<Self>) {
        self.run_load(Load::All, cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.run_load(Load::Refresh, cx);
    }

    /// Makes the commit `sha` a loaded row, paging while the history has more.
    pub fn reveal_sha(&mut self, sha: &str, cx: &mut Context<Self>) -> RevealStart {
        if self.store().row_of_sha(sha).is_some() {
            return RevealStart::Done(Revealed::Found);
        }
        if self.repo_id.is_none() || self.loading != Loading::Idle {
            return RevealStart::Done(Revealed::Cancelled);
        }
        let (done, answer) = async_channel::bounded(1);
        self.reveal_done = Some(done);
        self.run_load(Load::Until(sha.into()), cx);
        RevealStart::Paging(answer)
    }

    /// Stops the load call; the rows it got are still read.
    pub fn cancel_load(&mut self) {
        self.request = None;
    }

    fn run_load(&mut self, load: Load, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        if self.loading != Loading::Idle {
            return;
        }
        self.loading = match load {
            Load::Refresh => Loading::Refreshing,
            Load::More(_) | Load::All | Load::Until(_) => Loading::LoadingMore,
        };
        self.auto_refreshing = false;
        cx.notify();
        self.load = Some(cx.spawn(async move |this, cx| {
            let mut stopped = false;
            let mut failed = None;
            loop {
                let Ok(call) = this.update(cx, |this, cx| this.call_load(&load, &repo_id, cx))
                else {
                    return;
                };
                let answer = call.recv().await;
                let cancelled = answer.is_err();
                let outcome = answer.unwrap_or(Ok(()));
                let Ok((walk, before)) = this.update(cx, |this, cx| {
                    let before = this.packed.store().len();
                    // A walk restarted after a bad page must not fill the store beside this one.
                    this.stream = None;
                    (this.read_walk(before, cx), before)
                }) else {
                    return;
                };
                walk.await;
                let Ok(status) = this.update(cx, |this, cx| this.status(&repo_id, cx)) else {
                    return;
                };
                let status = status.await;
                let again = this.update(cx, |this, cx| {
                    match status {
                        Ok(status) => this.packed.apply_status(status.remaining, status.exhausted),
                        Err(error) => {
                            log::warn("graphView", "graph.status failed", Some(&error));
                        }
                    }
                    if let Err(detail) = &outcome {
                        this.walk_failed(Some(detail.clone()), cx);
                    }
                    cx.notify();
                    let wanted = match &load {
                        Load::All => true,
                        Load::Until(sha) => this.packed.store().row_of_sha(sha).is_none(),
                        Load::More(_) | Load::Refresh => false,
                    };
                    stopped = cancelled || this.request.is_none();
                    failed = outcome.as_ref().err().cloned();
                    wanted
                        && outcome.is_ok()
                        && !stopped
                        && !this.walk().exhausted
                        && this.packed.store().len() != before
                });
                if !matches!(again, Ok(true)) {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                if let (Load::Until(sha), Some(done)) = (&load, this.reveal_done.take()) {
                    let revealed = if let Some(detail) = failed {
                        Revealed::Failed(detail)
                    } else if stopped {
                        Revealed::Cancelled
                    } else if this.packed.store().row_of_sha(sha).is_some() {
                        Revealed::Found
                    } else if let Some(failure) = &this.failure {
                        Revealed::Failed(failure.detail.clone().unwrap_or_default())
                    } else {
                        Revealed::NotFound
                    };
                    this.revealed = Some((done, revealed));
                }
                this.set_idle(cx);
            })
            .ok();
        }));
    }

    /// Starts the load's call. Its answer comes on the channel, which closes unanswered when the
    /// call is cancelled.
    fn call_load(
        &mut self,
        load: &Load,
        repo_id: &str,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<Result<(), String>> {
        let (done, answer) = async_channel::bounded(1);
        let repo_id = repo_id.to_owned();
        let call = self.window.update(cx, |window, cx| match load {
            Load::Refresh => {
                let params = gitrpc::GraphRefreshParams { repo_id };
                let call = window.call(
                    bridge::GIT_SERVICE_GRAPH_REFRESH,
                    move |window_key| GitGraphRefreshArgs { window_key, params },
                    cx,
                );
                cx.spawn(async move |_, _| call.await.map(drop))
            }
            Load::More(_) | Load::All | Load::Until(_) => {
                let pages = match load {
                    Load::More(pages) => i64::from(*pages),
                    _ => 1,
                };
                let params = gitrpc::GraphLoadMoreParams {
                    repo_id,
                    pages: Some(pages),
                    range: None,
                };
                let call = window.call(
                    bridge::GIT_SERVICE_GRAPH_LOAD_MORE,
                    move |window_key| GitGraphLoadMoreArgs { window_key, params },
                    cx,
                );
                cx.spawn(async move |_, _| call.await.map(drop))
            }
        });
        self.request = Some(cx.spawn(async move |_, _| {
            done.try_send(call.await.map_err(|error| error.to_string()))
                .ok();
        }));
        answer
    }

    fn status(
        &mut self,
        repo_id: &str,
        cx: &mut Context<Self>,
    ) -> Task<Result<gitrpc::GraphStatusResult, kira_backend::CallError>> {
        let params = gitrpc::GraphStatusParams {
            repo_id: repo_id.to_owned(),
            range: None,
        };
        self.window.update(cx, |window, cx| {
            window.call(
                bridge::GIT_SERVICE_GRAPH_STATUS,
                move |window_key| GitGraphStatusArgs { window_key, params },
                cx,
            )
        })
    }

    /// Holds automatic refreshes while something over the graph must not move.
    pub fn set_suspended(&mut self, suspended: bool, cx: &mut Context<Self>) {
        self.suspended = suspended;
        if !suspended && std::mem::take(&mut self.refresh_wanted) {
            self.schedule_refresh(cx);
        }
    }

    fn schedule_refresh(&mut self, cx: &mut Context<Self>) {
        if self.suspended {
            self.refresh_wanted = true;
            return;
        }
        let now = cx.background_executor().now();
        let gap = self.refreshed_at.map_or(Duration::ZERO, |at| {
            REFRESH_MIN_GAP.saturating_sub(now.saturating_duration_since(at))
        });
        self.refresh_timer
            .call_after(gap.max(REFRESH_COALESCE), cx, |this: &mut Self, cx| {
                this.auto_refresh(cx);
            });
    }

    fn auto_refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading != Loading::Idle {
            self.refresh_wanted = true;
            return;
        }
        self.refresh(cx);
        self.auto_refreshing = true;
    }
}

fn lay_out(order: &GraphOrder, store: &CommitStore) -> LayoutStore {
    let plan = order.plan();
    let (offsets, rows) = project_layout_input(plan, store, store.len());
    let input = LayoutInput {
        from: 0,
        to: plan.len(),
        parent_offsets: &offsets,
        parent_rows: &rows,
        resolved_slots: &[],
    };
    let chunk = layout_append(input, &mut Frontier::default());
    let mut layout = LayoutStore::default();
    if layout.append(&chunk).is_err() {
        log::error("graphView", "the layout did not start at row 0", None);
    }
    layout
}

#[cfg(test)]
#[path = "graph_view_tests.rs"]
mod tests;
