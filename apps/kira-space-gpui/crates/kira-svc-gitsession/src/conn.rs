//! One window's session with the repositories it has open: its holds, its walks and the route of
//! its password prompts.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_git_porcelain::log::WalkSpec;
use kira_svc_gitclient::Call;
use kira_svc_gitcred::{Answer, Prompter, Request};
use kira_svc_oplog::Origin;
use kira_wire::gitclient::RepoSummary;
use kira_wire::gitpreflight::AutoFetchStatus;
use tokio_util::sync::CancellationToken;

use crate::RepoEntry;
use crate::checks::valid_arg;
use crate::error::GitError;
use crate::registry::{Hold, Registry};
use crate::remote::RemoteClient;
use crate::subscriber::ChangeKind;
use crate::walk::Walk;
use kira_svc_oplog::status;
use kira_wire::gitsession::RemoteProgress;

/// What a window is told of a repository it holds.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnEvent {
    RepoChanged {
        repo_id: String,
        kind: ChangeKind,
    },
    AutoFetch {
        repo_id: String,
        status: Option<AutoFetchStatus>,
    },
}

pub type Emit = Arc<dyn Fn(ConnEvent) + Send + Sync>;

/// A prompter that gives up when its window closes.
struct Withdrawing {
    inner: Arc<dyn Prompter>,
    closed: CancellationToken,
}

impl Prompter for Withdrawing {
    fn ask(&self, request: Request) -> BoxFuture<'_, Option<Answer>> {
        Box::pin(async move {
            tokio::select! {
                biased;
                () = self.closed.cancelled() => None,
                answer = self.inner.ask(request) => answer,
            }
        })
    }
}

#[derive(Default)]
struct Walks {
    graph: Option<Arc<Walk>>,
    review: Option<Arc<Walk>>,
}

impl Walks {
    fn all(&self) -> impl Iterator<Item = &Arc<Walk>> {
        self.graph.iter().chain(&self.review)
    }

    async fn dispose(self) {
        for walk in self.all() {
            walk.dispose().await;
        }
    }
}

/// A held repository. The subscription ends before the hold is given back.
struct Held {
    _changes: crate::Subscription,
    hold: Hold,
}

#[derive(Default)]
struct State {
    held: HashMap<String, Held>,
    walks: HashMap<String, Walks>,
    closed: bool,
}

pub struct Conn {
    origin: Origin,
    /// Never arms the background fetch.
    quiet: bool,
    emit: Emit,
    prompter: Option<Arc<dyn Prompter>>,
    state: Mutex<State>,
    closed: CancellationToken,
}

impl Conn {
    pub fn new(
        origin: Origin,
        quiet: bool,
        emit: Emit,
        prompter: Option<Arc<dyn Prompter>>,
    ) -> Arc<Self> {
        let closed = CancellationToken::new();
        let prompter = prompter.map(|inner| {
            let closed = closed.clone();
            Arc::new(Withdrawing { inner, closed }) as Arc<dyn Prompter>
        });
        Arc::new(Self {
            origin,
            quiet,
            emit,
            prompter,
            state: Mutex::default(),
            closed,
        })
    }

    /// Who the log names for work this window asks for.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// What a remote operation of this window runs with.
    pub fn remote_client(
        &self,
        progress: Option<Arc<dyn Fn(RemoteProgress) + Send + Sync>>,
    ) -> RemoteClient {
        RemoteClient {
            progress,
            prompter: self.prompter.clone(),
            ..RemoteClient::default()
        }
    }

    /// Opens the repository at `path` for this window; a second open of one it holds changes
    /// nothing.
    pub async fn open(
        self: &Arc<Self>,
        registry: &Arc<Registry>,
        call: &Call,
        git: &Path,
        path: &Path,
    ) -> Result<RepoSummary, GitError> {
        let hold = registry.acquire(call, git, path, self.quiet).await?;
        let mut summary = hold.repo.identity.summary.clone();
        summary.head = hold.last_head();
        let repo_id = summary.repo_id.clone();
        if lock(&self.state).held.contains_key(&repo_id) {
            return Ok(summary);
        }
        let conn = Arc::downgrade(self);
        let entry = Arc::downgrade(&hold);
        let id = repo_id.clone();
        let changes = hold.subscribe(move |kind| hear(&conn, &entry, &id, kind));
        // A window that closed, or a second open, won: the hold is given back outside the lock.
        let unused = {
            let mut state = lock(&self.state);
            let held = Held {
                _changes: changes,
                hold,
            };
            if state.closed || state.held.contains_key(&repo_id) {
                Some(held)
            } else {
                state.held.insert(repo_id, held);
                None
            }
        };
        drop(unused);
        Ok(summary)
    }

    /// The repository, once this window opened it.
    pub fn entry(&self, repo_id: &str) -> Result<Arc<RepoEntry>, GitError> {
        let state = lock(&self.state);
        let held = state.held.get(repo_id);
        held.map(|held| Arc::clone(&held.hold))
            .ok_or_else(GitError::not_held)
    }

    /// Logs a failure that no running operation covers; nothing without a hold.
    pub fn record_failure(&self, repo_id: &str, kind: &str, message: &str) {
        let Ok(entry) = self.entry(repo_id) else {
            return;
        };
        if let Some(log) = entry.log() {
            log.record(&self.origin, entry.meta(kind), status::ERROR, message);
        }
    }

    /// The walk of the graph, or of a review when `spec` names a range: the one already there if it
    /// covers the same revisions, else a new one.
    pub async fn walk(
        &self,
        repo_id: &str,
        spec: WalkSpec,
        page_size: usize,
        total: Option<usize>,
    ) -> Result<Arc<Walk>, GitError> {
        if let Some(range) = &spec.range {
            valid_arg("range.base", &range.base)?;
            valid_arg("range.branch", &range.branch)?;
        }
        for sha in &spec.stash_shas {
            valid_arg("stashSha", sha)?;
        }
        let (walk, old) = {
            let mut state = lock(&self.state);
            let Some(held) = state.held.get(repo_id) else {
                return Err(GitError::not_held());
            };
            let entry = Arc::clone(&held.hold);
            let walks = state.walks.entry(repo_id.to_owned()).or_default();
            let slot = match spec.range {
                Some(_) => &mut walks.review,
                None => &mut walks.graph,
            };
            match slot {
                Some(walk) if *walk.spec() == spec => (walk.clone(), None),
                _ => {
                    let walk = Walk::new(entry, spec, page_size, total);
                    (walk.clone(), slot.replace(walk))
                }
            }
        };
        // Outside the lock: a stream may hold the old walk for a whole page read.
        if let Some(old) = old {
            old.dispose().await;
        }
        Ok(walk)
    }

    /// The walk of the graph, without making one.
    pub fn graph_walk(&self, repo_id: &str) -> Option<Arc<Walk>> {
        lock(&self.state).walks.get(repo_id)?.graph.clone()
    }

    /// The walk of the review, without making one.
    pub fn review_walk(&self, repo_id: &str) -> Option<Arc<Walk>> {
        lock(&self.state).walks.get(repo_id)?.review.clone()
    }

    fn mark_walks_stale(&self, repo_id: &str) {
        if let Some(walks) = lock(&self.state).walks.get(repo_id) {
            walks.all().for_each(|walk| walk.mark_stale());
        }
    }

    /// Lets go of one repository; false when this window did not hold it.
    pub async fn close_repo(&self, repo_id: &str) -> bool {
        let (held, walks) = {
            let mut state = lock(&self.state);
            (state.held.remove(repo_id), state.walks.remove(repo_id))
        };
        // The walks stop before the hold goes: no repository closes under one.
        if let Some(walks) = walks {
            walks.dispose().await;
        }
        held.is_some()
    }

    /// The window is gone: its prompts are withdrawn and every repository let go.
    pub async fn close(&self) {
        self.closed.cancel();
        let (held, walks) = {
            let mut state = lock(&self.state);
            state.closed = true;
            (
                std::mem::take(&mut state.held),
                std::mem::take(&mut state.walks),
            )
        };
        for walks in walks.into_values() {
            walks.dispose().await;
        }
        drop(held);
    }
}

/// One signal of a held repository, passed to its window.
fn hear(conn: &Weak<Conn>, entry: &Weak<RepoEntry>, repo_id: &str, kind: ChangeKind) {
    let Some(conn) = conn.upgrade() else {
        return;
    };
    let repo_id = repo_id.to_owned();
    if kind == ChangeKind::AutoFetch {
        let status = entry.upgrade().and_then(|entry| entry.auto_fetch_status());
        (conn.emit)(ConnEvent::AutoFetch { repo_id, status });
        return;
    }
    if kind == ChangeKind::Refs {
        // Marked first: a window that asks again on the event must not get the old walk.
        conn.mark_walks_stale(&repo_id);
    }
    (conn.emit)(ConnEvent::RepoChanged { repo_id, kind });
}
