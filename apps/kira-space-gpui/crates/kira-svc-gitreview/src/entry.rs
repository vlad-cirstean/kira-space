//! The review attached to every open repository.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, KeyedLock};
use kira_svc_gitclient::Call;
use kira_svc_gitsession::{Attached, EntryExtension, RepoEntry};
use tokio::sync::{RwLock, oneshot};

use crate::error::ReviewError;
use crate::store::Store;

/// A file of a branch: repository, branch, path.
pub(crate) type FileKey = (String, String, String);

/// One per program: the store, and one mark or promotion of a file at a time.
pub struct GitReviews {
    pub(crate) store: Arc<Store>,
    pub(crate) files: KeyedLock<FileKey>,
}

/// What one open repository keeps.
#[derive(Default)]
pub(crate) struct State {
    /// The last ready range: base, branch and its commit count.
    pub(crate) count: Mutex<Option<(String, String, i64)>>,
    /// Held by every write under way; a teardown waits for them.
    writes: Arc<RwLock<()>>,
}

struct PerRepo(Arc<State>);

impl Attached for PerRepo {
    fn refs_changed(&self) {
        *lock(&self.0.count) = None;
    }

    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            drop(self.0.writes.write().await);
        })
    }
}

impl EntryExtension for GitReviews {
    fn attach(&self, _entry: &Arc<RepoEntry>) -> Box<dyn Attached> {
        Box::new(PerRepo(Arc::default()))
    }

    fn closed(&self) {
        self.store.close();
    }
}

impl GitReviews {
    /// Reviews kept in the file at `path`.
    pub fn new(ctx: &Ctx, path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            store: Store::new(ctx, path),
            files: KeyedLock::default(),
        })
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// Runs after a write that changed a comment; only the first hook is kept.
    pub fn on_comments(&self, hook: impl Fn(&str, &str) + Send + Sync + 'static) {
        self.store.on_comments(hook);
    }

    /// The review of `entry`; `None` unless its registry has this extension.
    pub fn of(self: &Arc<Self>, entry: &Arc<RepoEntry>) -> Option<RepoReview> {
        let state = entry.attached::<PerRepo>()?.0.clone();
        Some(RepoReview {
            hub: self.clone(),
            entry: entry.clone(),
            state,
        })
    }
}

/// The review of one open repository.
#[derive(Clone)]
pub struct RepoReview {
    pub(crate) hub: Arc<GitReviews>,
    pub(crate) entry: Arc<RepoEntry>,
    pub(crate) state: Arc<State>,
}

impl RepoReview {
    pub(crate) fn store(&self) -> &Store {
        &self.hub.store
    }

    pub(crate) fn repo(&self) -> &str {
        &self.entry.repo.identity.summary.repo_id
    }

    pub(crate) fn key(&self, branch: &str, path: &str) -> FileKey {
        (self.repo().to_owned(), branch.to_owned(), path.to_owned())
    }

    pub(crate) async fn touch(&self, call: &Call, branch: &str) -> Result<(), ReviewError> {
        self.store().touch(&call.ctx, self.repo(), branch).await
    }

    /// Runs `work` to its end in a task of its own: a caller that leaves must not stop it between
    /// the removed lines it captures and the record that replaces theirs.
    pub(crate) async fn run_to_end<T, F>(
        &self,
        call: &Call,
        work: impl FnOnce(Self, Call) -> F + Send + 'static,
    ) -> Result<T, ReviewError>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, ReviewError>> + Send + 'static,
    {
        let review = self.clone();
        let own = Call {
            ctx: call.ctx.detached(),
            op: call.op.clone(),
            origin: call.origin.clone(),
        };
        let (done, result) = oneshot::channel();
        call.ctx.detached().spawn("review write", async move {
            let writes = review.state.writes.clone();
            let _write = writes.read_owned().await;
            done.send(work(review, own).await).ok();
            Ok(())
        });
        // Only a task that panicked or never ran drops the sender.
        result.await.unwrap_or(Err(ReviewError::StoreClosed))
    }

    /// The tip of `branch` in the ref snapshot.
    pub(crate) async fn tip(&self, call: &Call, branch: &str) -> Result<String, ReviewError> {
        let refs = self.entry.refs(call).await?;
        kira_svc_gitsession::find_branch_ref(&refs, branch)
            .map(|row| row.object_id.clone())
            .ok_or(ReviewError::BranchNotFound)
    }

    /// The branch's tip and its merge base with `base`.
    pub(crate) async fn range(
        &self,
        call: &Call,
        base: &str,
        branch: &str,
    ) -> Result<(String, String), ReviewError> {
        let tip = self.tip(call, branch).await?;
        let found = self.entry.merge_base(call, base, branch).await?;
        let base = found.ok_or(ReviewError::UnrelatedHistories)?;
        Ok((tip, base))
    }
}
