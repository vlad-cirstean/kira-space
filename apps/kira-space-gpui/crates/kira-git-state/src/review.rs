//! One branch under review: the base it is read against, its commits, and whether either moved
//! since they were shown.

use std::collections::{HashMap, HashSet};

use gpui::{AppContext as _, Context, Entity, Subscription, Task};
use kira_core::log;
use kira_core::streams::Streams;
use kira_wire::gitreview::BaseResolution;
use kira_wire::gitrpc;

use crate::client::GitWindow;
use crate::commit_detail::Detail;
use crate::graph_stream::{GraphMessage, GraphPlane, credit_message, open_message};
use crate::packed_stream::{Applied, PackedStream, Walk};
use crate::scope::{on_repo_changed, request};
use crate::store::{CommitStore, PackedChunk};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Resolving,
    /// No base could be picked: the user names one.
    Ask,
    Unrelated,
    Empty,
    Listing,
    Error(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Commits,
    Files,
    Comments,
}

fn differs(a: &BaseResolution, b: &BaseResolution) -> bool {
    a.base != b.base
        || a.range.kind != b.range.kind
        || (a.range.kind == "ready" && a.range.commit_count != b.range.commit_count)
}

pub struct Review {
    window: Entity<GitWindow>,
    streams: Entity<Streams<GraphPlane>>,
    repo_id: Option<String>,
    branch: Option<String>,
    base: Option<String>,
    phase: Phase,
    resolution: Option<BaseResolution>,
    /// A newer resolution the user has not taken yet.
    pending: Option<BaseResolution>,
    pane: Pane,
    packed: PackedStream,
    expanded: HashSet<String>,
    expansions: HashMap<String, Entity<Detail>>,
    /// The base override of the last comparison asked for.
    asked_base: Option<String>,
    /// Moves with every new target or base.
    generation: u64,
    /// A newer resolution replaces the shown one without asking.
    auto_apply: bool,
    resolving: Option<Task<()>>,
    reading: Option<Task<()>>,
    loading: Option<Task<()>>,
    checking: Option<Task<()>>,
    _changed: Subscription,
}

impl Review {
    pub fn new(window: Entity<GitWindow>, auto_apply: bool, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, kind, cx| {
                if kind == "refsChanged" {
                    this.check_now(cx);
                }
            },
        );
        Self {
            window,
            streams: cx.new(|_| Streams::default()),
            repo_id: None,
            branch: None,
            base: None,
            phase: Phase::Idle,
            resolution: None,
            pending: None,
            pane: Pane::Commits,
            packed: PackedStream::in_place(),
            expanded: HashSet::new(),
            expansions: HashMap::new(),
            asked_base: None,
            generation: 0,
            auto_apply,
            resolving: None,
            reading: None,
            loading: None,
            checking: None,
            _changed: changed,
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    pub fn resolution(&self) -> Option<&BaseResolution> {
        self.resolution.as_ref()
    }

    /// The branch or its base moved since they were shown.
    pub fn stale(&self) -> bool {
        self.pending.is_some()
    }

    pub fn pane(&self) -> Pane {
        self.pane
    }

    pub fn set_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        self.pane = pane;
        cx.notify();
    }

    pub fn store(&self) -> &CommitStore {
        self.packed.store()
    }

    pub fn walk(&self) -> &Walk {
        self.packed.walk()
    }

    pub fn streaming(&self) -> bool {
        self.reading.is_some()
    }

    pub fn loading_more(&self) -> bool {
        self.loading.is_some()
    }

    fn abort(&mut self) {
        self.resolving = None;
        self.reading = None;
        self.loading = None;
        self.checking = None;
    }

    /// Everything shown for the old range goes.
    fn drop_range(&mut self) {
        self.abort();
        self.expanded.clear();
        self.expansions.clear();
        self.packed.reset();
        self.pending = None;
    }

    pub fn set_target(
        &mut self,
        repo_id: String,
        branch: String,
        base: Option<String>,
        pane: Pane,
        cx: &mut Context<Self>,
    ) {
        self.generation += 1;
        self.drop_range();
        self.repo_id = Some(repo_id);
        self.branch = Some(branch);
        self.base = None;
        self.resolution = None;
        self.pane = pane;
        self.resolve(base, cx);
    }

    pub fn clear_target(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.drop_range();
        self.branch = None;
        self.base = None;
        self.resolution = None;
        self.pane = Pane::Commits;
        self.phase = Phase::Idle;
        cx.notify();
    }

    pub fn set_base(&mut self, base: String, cx: &mut Context<Self>) {
        if self.repo_id.is_none() || self.branch.is_none() {
            return;
        }
        self.generation += 1;
        self.drop_range();
        self.pane = Pane::Commits;
        self.resolve(Some(base), cx);
    }

    /// Reviews the base against the branch instead.
    pub fn swap_base_and_branch(&mut self, cx: &mut Context<Self>) {
        let ready = self
            .resolution
            .as_ref()
            .filter(|r| r.range.kind == "ready")
            .and_then(|r| r.base.clone());
        let (Some(repo_id), Some(branch), Some(old_base)) =
            (self.repo_id.clone(), self.branch.clone(), ready)
        else {
            return;
        };
        self.set_target(repo_id, old_base, Some(branch), Pane::Commits, cx);
    }

    fn resolve_call(
        &mut self,
        base: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<BaseResolution, kira_backend::CallError>>> {
        let params = gitrpc::ReviewResolveBaseParams {
            repo_id: self.repo_id.clone()?,
            branch: self.branch.clone()?,
            base,
        };
        Some(request!(
            self.window,
            GIT_SERVICE_REVIEW_RESOLVE_BASE,
            GitReviewResolveBaseArgs,
            params,
            cx
        ))
    }

    /// Compares again, keeping the base the user picked.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.drop_range();
        self.resolve(self.asked_base.clone(), cx);
    }

    fn resolve(&mut self, base: Option<String>, cx: &mut Context<Self>) {
        self.asked_base.clone_from(&base);
        self.phase = Phase::Resolving;
        cx.notify();
        let Some(call) = self.resolve_call(base, cx) else {
            return;
        };
        self.resolving = Some(cx.spawn(async move |this, cx| {
            let resolved = call.await;
            this.update(cx, |this, cx| {
                match resolved {
                    Ok(resolved) => this.show(resolved, cx),
                    Err(error) => this.phase = Phase::Error(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn show(&mut self, resolved: BaseResolution, cx: &mut Context<Self>) {
        self.base = resolved.base.clone();
        self.phase = match resolved.range.kind.as_str() {
            "ask" => Phase::Ask,
            "unrelated" => Phase::Unrelated,
            "empty" => Phase::Empty,
            _ => Phase::Listing,
        };
        self.resolution = Some(resolved);
        if self.phase == Phase::Listing {
            let resume = self.packed.store().len();
            self.reading = self.read_walk(resume, cx);
        }
        cx.notify();
    }

    fn range(&self) -> Option<gitrpc::CommitRangeParams> {
        Some(gitrpc::CommitRangeParams {
            base: self.base.clone()?,
            branch: self.branch.clone()?,
        })
    }

    fn read_walk(&mut self, resume: u32, cx: &mut Context<Self>) -> Option<Task<()>> {
        let params = gitrpc::GraphStreamParams {
            repo_id: self.repo_id.clone()?,
            resume_through_row: Some(i64::from(resume)),
            range: Some(self.range()?),
        };
        let ready = self.window.update(cx, |window, cx| window.when_ready(cx));
        let window_key = self.window.read(cx).window_key().to_owned();
        let streams = self.streams.clone();
        Some(cx.spawn(async move |this, cx| {
            let outcome: Result<(), String> = async {
                ready.await.map_err(|error| error.to_string())?;
                let request = streams
                    .update(cx, |streams, cx| {
                        streams.request(|id| open_message(id, &window_key, &params), cx)
                    })
                    .map_err(|error| error.to_string())?;
                while let Ok(Some(message)) = request.next().await {
                    match message {
                        GraphMessage::Page(page) => {
                            let walk = Walk {
                                remaining: page.chunk.remaining,
                                exhausted: page.chunk.exhausted,
                                source: page.chunk.source,
                            };
                            let go_on = this
                                .update(cx, |this, cx| this.apply(walk, page.rows.as_ref(), cx));
                            if !matches!(go_on, Ok(true)) {
                                return Ok(());
                            }
                            request.send(credit_message(request.id()));
                        }
                        GraphMessage::End(None) => break,
                        GraphMessage::End(Some(error)) => return Err(error.message),
                        GraphMessage::Unreadable(error) => return Err(error),
                    }
                }
                Ok(())
            }
            .await;
            this.update(cx, |this, cx| {
                if let Err(error) = outcome {
                    this.phase = Phase::Error(error);
                }
                this.reading = None;
                cx.notify();
            })
            .ok();
        }))
    }

    /// Whether the walk should go on.
    fn apply(&mut self, walk: Walk, rows: Option<&PackedChunk>, cx: &mut Context<Self>) -> bool {
        match self.packed.apply(walk, rows) {
            Applied::Corrupted => {
                log::warn("review", "a page did not fit; walking from row 0", None);
                self.reading = self.read_walk(0, cx);
                false
            }
            Applied::Unrecoverable => {
                self.phase = Phase::Error("the commit stream is corrupted".into());
                self.reading = None;
                cx.notify();
                false
            }
            Applied::Live { .. } | Applied::Staged { .. } => {
                cx.notify();
                true
            }
        }
    }

    pub fn load_more(&mut self, pages: u32, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        let (Some(repo_id), Some(range)) = (self.repo_id.clone(), self.range()) else {
            return;
        };
        let params = gitrpc::GraphLoadMoreParams {
            repo_id,
            pages: Some(i64::from(pages)),
            range: Some(range),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_GRAPH_LOAD_MORE,
            GitGraphLoadMoreArgs,
            params,
            cx
        );
        self.loading = Some(cx.spawn(async move |this, cx| {
            // A failed load still reads what the walk has.
            if let Err(error) = call.await {
                log::warn("review", "graph.loadMore failed", Some(&error));
            }
            this.update(cx, |this, cx| {
                let resume = this.packed.store().len();
                this.reading = this.read_walk(resume, cx);
                this.loading = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Takes the newer resolution the banner offered.
    pub fn acknowledge_stale(&mut self, cx: &mut Context<Self>) {
        if let Some(fresh) = self.pending.take() {
            self.drop_range();
            self.show(fresh, cx);
        }
    }

    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        if matches!(self.phase, Phase::Idle | Phase::Resolving) || self.resolution.is_none() {
            return;
        }
        let generation = self.generation;
        let Some(call) = self.resolve_call(self.base.clone(), cx) else {
            return;
        };
        self.checking = Some(cx.spawn(async move |this, cx| {
            let fresh = call.await;
            this.update(cx, |this, cx| {
                let Ok(fresh) = fresh else {
                    return;
                };
                let moved = this.generation == generation
                    && this.resolution.as_ref().is_some_and(|r| differs(r, &fresh));
                if !moved {
                    return;
                }
                if this.auto_apply {
                    this.drop_range();
                    this.show(fresh, cx);
                } else {
                    this.pending = Some(fresh);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The open commits, in no order.
    pub fn expanded_commits(&self) -> impl Iterator<Item = (&str, &Entity<Detail>)> {
        self.expanded
            .iter()
            .filter_map(|sha| Some((sha.as_str(), self.expansions.get(sha)?)))
    }

    pub fn expanded(&self, sha: &str) -> Option<&Entity<Detail>> {
        self.expansions
            .get(sha)
            .filter(|_| self.expanded.contains(sha))
    }

    pub fn toggle(&mut self, sha: &str, cx: &mut Context<Self>) {
        cx.notify();
        if self.expanded.remove(sha) {
            return;
        }
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        self.expanded.insert(sha.to_owned());
        if !self.expansions.contains_key(sha) {
            let window = self.window.clone();
            let detail = cx.new(|cx| {
                let mut detail = Detail::new(window);
                detail.set_repo_id(Some(repo_id), cx);
                detail.select(Some(sha.to_owned()), cx);
                detail
            });
            self.expansions.insert(sha.to_owned(), detail);
        }
    }
}
