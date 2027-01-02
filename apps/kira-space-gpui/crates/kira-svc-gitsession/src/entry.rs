//! One open repository, shared by all who hold it.

use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kira_base::sync::lock;
use kira_git_porcelain::branch_list::BranchListRow;
use kira_service::{Clock, Ctx};
use kira_svc_gitclient::catfile::Session;
use kira_svc_gitclient::{Call, Repo, Signal, resolve_head};
use kira_svc_gitcred::Broker;
use kira_svc_oplog::{Log, Origin};
use kira_wire::gitclient::HeadState;
use kira_wire::gitsession::RefsResult;
use kira_wire::porcelain::{CommitDetail, FileDiffBody};
use tokio::sync::{OnceCell, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::auto_fetch;
use crate::cache::{Lru, Slot};
use crate::error::GitError;
use crate::extension::{Attached, EntryExtension};
use crate::meta::Meta;
use crate::remote;
use crate::settings::GitSettings;
use crate::subscriber::{ChangeKind, Subscriber};

#[derive(Default)]
struct Subscribers {
    next: u64,
    live: HashMap<u64, Arc<Subscriber>>,
}

struct Head {
    state: HeadState,
    stale: bool,
}

pub(crate) struct Caches {
    pub(crate) refs: Slot<RefsResult>,
    pub(crate) branch_list: Slot<Vec<BranchListRow>>,
    /// The two below carry the generation they were read in.
    pub(crate) detail: Lru<(String, i64), (u64, CommitDetail)>,
    pub(crate) merge_base: Lru<(String, String), (u64, Option<String>)>,
    /// A patch by its two commits and path, with its size. Never stale.
    pub(crate) diff: Lru<(String, String, String), (FileDiffBody, u64)>,
    pub(crate) meta: Meta,
}

/// Entries kept of commit details and of merge bases.
const SMALL_CACHE: u64 = 64;
const DIFF_CACHE_BYTES: u64 = 4 << 20;

impl Caches {
    fn new() -> Self {
        Self {
            refs: Slot::default(),
            branch_list: Slot::default(),
            detail: Lru::new(SMALL_CACHE),
            merge_base: Lru::new(SMALL_CACHE),
            diff: Lru::new(DIFF_CACHE_BYTES),
            meta: Meta::default(),
        }
    }

    fn clear(&self) {
        self.refs.clear();
        self.branch_list.clear();
        self.detail.clear();
        self.merge_base.clear();
        self.diff.clear();
        self.meta.clear();
    }
}

/// What an entry gets from the registry.
#[derive(Clone)]
pub(crate) struct Wiring {
    pub(crate) log: Option<Log>,
    pub(crate) broker: Option<Arc<Broker>>,
    pub(crate) settings: Arc<dyn GitSettings>,
    /// Whether another holder has the repository at a path open.
    pub(crate) is_open: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

pub struct RepoEntry {
    pub repo: Repo,
    pub(crate) wiring: Wiring,
    pub(crate) caches: Caches,
    pub(crate) remote: remote::slot::Slot,
    pub(crate) auto_fetch: Mutex<auto_fetch::State>,
    /// `core.askPass`.
    pub(crate) ask_pass: OnceCell<String>,
    ctx: Ctx,
    /// Cancelled first in teardown: work that outlives its caller ends with it.
    life: CancellationToken,
    torn: AtomicBool,
    /// Bumped with every cache drop; a reader stores only what it read in the same generation.
    generation: AtomicU64,
    head: Mutex<Head>,
    subscribers: Mutex<Subscribers>,
    cat_file: Mutex<Option<Arc<Session>>>,
    attached: OnceLock<Vec<Box<dyn Attached>>>,
    /// Cancelled once the watcher and its reader are gone.
    watch_done: CancellationToken,
}

struct Stale<'a>(&'a RepoEntry);

impl Drop for Stale<'_> {
    fn drop(&mut self) {
        self.0.invalidate_after_write();
    }
}

/// Unsubscribes when dropped.
pub struct Subscription {
    entry: Weak<RepoEntry>,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let Some(entry) = self.entry.upgrade() else {
            return;
        };
        let removed = lock(&entry.subscribers).live.remove(&self.id);
        if let Some(subscriber) = removed {
            subscriber.close();
        }
    }
}

impl RepoEntry {
    pub(crate) fn start(
        ctx: &Ctx,
        repo: Repo,
        signals: mpsc::Receiver<Signal>,
        watch: impl Future<Output = ()> + Send + 'static,
        wiring: Wiring,
        extensions: &[Arc<dyn EntryExtension>],
    ) -> Arc<Self> {
        let (ctx, life) = ctx.detached().cancellable();
        let head = Head {
            state: repo.identity.summary.head.clone(),
            stale: false,
        };
        let entry = Arc::new(Self {
            repo,
            wiring,
            caches: Caches::new(),
            remote: Default::default(),
            auto_fetch: Mutex::default(),
            ask_pass: OnceCell::new(),
            ctx,
            life,
            torn: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            head: Mutex::new(head),
            subscribers: Mutex::default(),
            cat_file: Mutex::default(),
            attached: OnceLock::new(),
            watch_done: CancellationToken::new(),
        });
        let attached = extensions.iter().map(|one| one.attach(&entry)).collect();
        // Set before the reader starts, so no signal passes an extension by.
        entry.attached.get_or_init(|| attached);
        entry.follow(signals, watch);
        entry
    }

    fn follow(
        self: &Arc<Self>,
        mut signals: mpsc::Receiver<Signal>,
        watch: impl Future<Output = ()> + Send + 'static,
    ) {
        let entry = Arc::downgrade(self);
        let life = self.life.clone();
        let done = self.watch_done.clone().drop_guard();
        let read = async move {
            loop {
                let signal = tokio::select! {
                    () = life.cancelled() => break,
                    signal = signals.recv() => signal,
                };
                let (Some(signal), Some(entry)) = (signal, entry.upgrade()) else {
                    break;
                };
                entry.note(signal);
            }
            // The watch ends once the receiver is gone.
            drop(signals);
        };
        self.ctx.spawn("git watch", async move {
            let _done = done;
            tokio::join!(read, watch);
            Ok(())
        });
    }

    /// The folder git runs in: the worktree, or the git folder of a bare repository.
    pub fn dir(&self) -> &PathBuf {
        let identity = &self.repo.identity;
        identity.root.as_ref().unwrap_or(&identity.git_dir)
    }

    /// What an extension keeps for this entry.
    pub fn attached<T: Attached>(&self) -> Option<&T> {
        let all = self.attached.get()?;
        all.iter().find_map(|one| {
            let any: &dyn Any = one.as_ref();
            any.downcast_ref()
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn is_torn_down(&self) -> bool {
        self.torn.load(Ordering::SeqCst)
    }

    fn note(&self, signal: Signal) {
        let kind = match signal {
            Signal::RefsChanged => ChangeKind::Refs,
            Signal::WorktreeChanged => ChangeKind::Worktree,
        };
        if kind == ChangeKind::Refs {
            // Dropped before anyone hears of it, so a client that asks again reads nothing old.
            self.generation.fetch_add(1, Ordering::SeqCst);
            lock(&self.head).stale = true;
            for attached in self.attached.get().into_iter().flatten() {
                attached.refs_changed();
            }
        }
        self.publish(kind);
    }

    pub(crate) fn publish(&self, kind: ChangeKind) {
        for subscriber in lock(&self.subscribers).live.values() {
            subscriber.note(kind);
        }
    }

    pub(crate) fn log(&self) -> Option<&Log> {
        self.wiring.log.as_ref()
    }

    pub(crate) fn is_open_elsewhere(&self, path: &str) -> bool {
        (self.wiring.is_open)(path)
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.ctx.clock()
    }

    pub(crate) fn ctx(&self) -> &Ctx {
        &self.ctx
    }

    pub(crate) fn life(&self) -> &CancellationToken {
        &self.life
    }

    /// A task of the entry. It watches [`RepoEntry::life`].
    pub(crate) fn spawn(
        &self,
        name: &'static str,
        work: impl Future<Output = ()> + Send + 'static,
    ) {
        self.ctx.spawn(name, async move {
            work.await;
            Ok(())
        });
    }

    /// A call of the entry's own, for work no caller asked for.
    pub(crate) fn own_call(&self, origin: Origin) -> Call {
        Call {
            origin: Some(origin),
            ..Call::new(self.ctx.child())
        }
    }

    /// The kept value of `key`, else `read`'s.
    pub(crate) async fn meta_value(
        &self,
        key: &str,
        read: impl Future<Output = Result<String, GitError>>,
    ) -> Result<String, GitError> {
        let epoch = match self.caches.meta.get(key, self.clock().instant()) {
            Ok(value) => return Ok(value),
            Err(epoch) => epoch,
        };
        let value = read.await?;
        let now = self.clock().instant();
        self.caches
            .meta
            .set(epoch, key.to_owned(), now, value.clone());
        Ok(value)
    }

    /// Runs `work` in a task of the entry and waits for it: a caller that leaves does not drop it.
    pub(crate) async fn own_task<T: Send + 'static>(
        &self,
        name: &'static str,
        work: impl Future<Output = Result<T, GitError>> + Send + 'static,
    ) -> Result<T, GitError> {
        let (done, result) = oneshot::channel();
        self.ctx.spawn(name, async move {
            done.send(work.await).ok();
            Ok(())
        });
        // Only a task that panicked drops the sender.
        result.await.unwrap_or_else(|_| Err(GitError::torn_down()))
    }

    /// Drops what a write changes, without waiting for the watcher, which may have been lost.
    fn invalidate_after_write(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.caches.meta.clear();
        lock(&self.head).stale = true;
    }

    pub(crate) fn invalidate_on_drop(&self) -> impl Drop + '_ {
        Stale(self)
    }

    /// Keeps a head read in `generation`, unless the refs moved since.
    pub(crate) fn set_head(&self, generation: u64, state: &HeadState) {
        let mut head = lock(&self.head);
        if self.generation() == generation {
            head.state = state.clone();
            head.stale = false;
        }
    }

    pub(crate) fn last_head(&self) -> HeadState {
        lock(&self.head).state.clone()
    }

    pub fn signal_change_requests(&self) {
        self.publish(ChangeKind::ChangeRequests);
    }

    /// `deliver` hears of every later change until the subscription is dropped. After a teardown it
    /// hears nothing.
    pub fn subscribe(
        self: &Arc<Self>,
        deliver: impl Fn(ChangeKind) + Send + Sync + 'static,
    ) -> Subscription {
        let mut subscribers = lock(&self.subscribers);
        subscribers.next += 1;
        let id = subscribers.next;
        // Checked under the lock that teardown drains the map under.
        if !self.is_torn_down() {
            let subscriber = Subscriber::start(&self.ctx, self.life.child_token(), deliver);
            subscribers.live.insert(id, subscriber);
        }
        Subscription {
            entry: Arc::downgrade(self),
            id,
        }
    }

    /// The live head, read again only after the refs changed.
    pub async fn head(&self, call: &Call) -> Result<HeadState, GitError> {
        {
            let head = lock(&self.head);
            if !head.stale {
                return Ok(head.state.clone());
            }
        }
        let generation = self.generation();
        let permit = self.repo.read(&call.ctx).await.map_err(|cancelled| {
            GitError::new(kira_wire::codes::GIT_CANCELLED, cancelled.to_string())
        })?;
        let runner = self.repo.runner();
        let state = resolve_head(call, runner.as_ref(), &self.repo.git(), self.dir()).await?;
        drop(permit);
        self.set_head(generation, &state);
        Ok(state)
    }

    /// The `cat-file` pair, started on first use. It is refused after a teardown, which would
    /// otherwise leave a pair that nothing closes.
    pub fn cat_file(&self) -> Result<Arc<Session>, GitError> {
        let mut slot = lock(&self.cat_file);
        if self.is_torn_down() {
            return Err(GitError::torn_down());
        }
        let session = slot.get_or_insert_with(|| {
            Arc::new(Session::new(
                &self.ctx,
                self.repo.runner(),
                self.repo.git().to_path_buf(),
                self.dir().clone(),
                0,
            ))
        });
        Ok(session.clone())
    }

    /// Forgets the pair; the caller closes it outside every lock. It starts again on next use.
    pub(crate) fn detach_cat_file(&self) -> Option<Arc<Session>> {
        lock(&self.cat_file).take()
    }

    pub(crate) async fn teardown(&self) {
        if self.torn.swap(true, Ordering::SeqCst) {
            return;
        }
        self.life.cancel();
        self.disable_auto_fetch();
        for attached in self.attached.get().into_iter().flatten() {
            attached.stop().await;
        }
        self.remote.force_cancel();
        // What the cancelled transfer moved is still read back.
        self.remote.idle().await;
        // A local write finishes; its git is not left behind.
        drop(self.repo.write(&self.ctx.detached()).await);
        self.watch_done.cancelled().await;
        if let Some(session) = self.detach_cat_file() {
            session.close().await;
        }
        self.caches.clear();
        let subscribers = std::mem::take(&mut lock(&self.subscribers).live);
        for subscriber in subscribers.into_values() {
            subscriber.close();
        }
    }
}
