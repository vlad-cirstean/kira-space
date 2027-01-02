//! The open repositories, one entry per repository id, counted by holds.

use std::collections::HashMap;
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_service::Ctx;
use kira_svc_gitclient::{Call, Identity, Repo, Runner, identify, pin_common_dir, watch};
use kira_svc_gitcred::Broker;
use kira_svc_oplog::Log;
use kira_wire::codes;
use tokio_util::sync::CancellationToken;

use crate::entry::{RepoEntry, Wiring};
use crate::error::GitError;
use crate::extension::EntryExtension;
use crate::settings::GitSettings;

/// How long an entry with no holder stays, so that a reload reuses it.
pub const LINGER: Duration = Duration::from_secs(5 * 60);

pub struct Deps {
    pub ctx: Ctx,
    pub runner: Arc<dyn Runner>,
    /// The log of operations; `runner` records the runs themselves.
    pub log: Option<Log>,
    /// `None` leaves every credential prompt to git's own configuration.
    pub broker: Option<Arc<Broker>>,
    pub settings: Arc<dyn GitSettings>,
    pub extensions: Vec<Arc<dyn EntryExtension>>,
    pub linger: Duration,
}

struct Open {
    entry: Arc<RepoEntry>,
    holds: usize,
    /// A linger timer acts only on the generation it was started for.
    timer_generation: u64,
    timer: Option<CancellationToken>,
}

#[derive(Default)]
struct State {
    open: HashMap<String, Open>,
    closed: bool,
}

pub struct Registry {
    deps: Deps,
    /// Never held across an await, and no entry is called under it.
    state: Mutex<State>,
    /// One entry is built at a time, so a repository never gets two watchers.
    building: tokio::sync::Mutex<()>,
}

/// One reference to an open repository. Dropping it releases it.
pub struct Hold {
    registry: Arc<Registry>,
    entry: Arc<RepoEntry>,
}

impl Deref for Hold {
    type Target = Arc<RepoEntry>;

    fn deref(&self) -> &Self::Target {
        &self.entry
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.registry.release(&self.entry);
    }
}

impl Registry {
    pub fn new(deps: Deps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            state: Mutex::default(),
            building: tokio::sync::Mutex::new(()),
        })
    }

    /// Holds the repository at `path`, opening it unless it already is. A `quiet` holder never
    /// starts the background fetch.
    pub async fn acquire(
        self: &Arc<Self>,
        call: &Call,
        git: &Path,
        path: &Path,
        quiet: bool,
    ) -> Result<Hold, GitError> {
        let hold = self.hold(call, git, path).await?;
        if !quiet {
            hold.want_auto_fetch();
            hold.ensure_auto_fetch();
        }
        Ok(hold)
    }

    /// Starts the background fetches that a changed setting asks for.
    pub fn reconcile_auto_fetch(&self) {
        let entries: Vec<_> = lock(&self.state)
            .open
            .values()
            .map(|open| open.entry.clone())
            .collect();
        for entry in entries {
            entry.ensure_auto_fetch();
        }
    }

    async fn hold(
        self: &Arc<Self>,
        call: &Call,
        git: &Path,
        path: &Path,
    ) -> Result<Hold, GitError> {
        let identity = identify(call, self.deps.runner.as_ref(), git, path).await?;
        let _building = self.building.lock().await;
        if let Some(hold) = self.join(&identity.summary.repo_id, git)? {
            return Ok(hold);
        }
        let entry = self.open(identity, git).await?;
        let repo_id = entry.repo.identity.summary.repo_id.clone();
        {
            let mut state = lock(&self.state);
            if !state.closed {
                state.open.insert(
                    repo_id,
                    Open {
                        entry: entry.clone(),
                        holds: 1,
                        timer_generation: 0,
                        timer: None,
                    },
                );
                return Ok(Hold {
                    registry: self.clone(),
                    entry,
                });
            }
        }
        entry.teardown().await;
        Err(GitError::torn_down())
    }

    fn join(self: &Arc<Self>, repo_id: &str, git: &Path) -> Result<Option<Hold>, GitError> {
        let mut state = lock(&self.state);
        if state.closed {
            return Err(GitError::torn_down());
        }
        let Some(open) = state.open.get_mut(repo_id) else {
            return Ok(None);
        };
        open.holds += 1;
        open.timer_generation += 1;
        if let Some(timer) = open.timer.take() {
            timer.cancel();
        }
        open.entry.repo.set_git(git);
        Ok(Some(Hold {
            registry: self.clone(),
            entry: open.entry.clone(),
        }))
    }

    async fn open(
        self: &Arc<Self>,
        identity: Identity,
        git: &Path,
    ) -> Result<Arc<RepoEntry>, GitError> {
        let (common_dir, git_dir) = (identity.common_dir.clone(), identity.git_dir.clone());
        let watched = common_dir.clone();
        let (signals, watch) = self
            .deps
            .ctx
            .blocking(move || watch(&watched, &git_dir))
            .await
            .map_err(|error| GitError::new(codes::INTERNAL, error.into_wire().message))?
            .map_err(|error| GitError::new(codes::GIT_UNKNOWN, error.to_string()))?;
        let runner = pin_common_dir(self.deps.runner.clone(), common_dir);
        let repo = Repo::new(identity, runner, git);
        Ok(RepoEntry::start(
            &self.deps.ctx,
            repo,
            signals,
            watch,
            self.wiring(),
            &self.deps.extensions,
        ))
    }

    fn wiring(self: &Arc<Self>) -> Wiring {
        let registry = Arc::downgrade(self);
        Wiring {
            log: self.deps.log.clone(),
            broker: self.deps.broker.clone(),
            settings: self.deps.settings.clone(),
            is_open: Arc::new(move |path| {
                registry
                    .upgrade()
                    .is_some_and(|registry| registry.is_open(path))
            }),
        }
    }

    /// The last release closes the `cat-file` pair and starts the linger timer.
    fn release(self: &Arc<Self>, entry: &Arc<RepoEntry>) {
        let repo_id = entry.repo.identity.summary.repo_id.clone();
        let (session, generation, timer) = {
            let mut state = lock(&self.state);
            let Some(open) = state.open.get_mut(&repo_id) else {
                return;
            };
            if !Arc::ptr_eq(&open.entry, entry) {
                return;
            }
            open.holds -= 1;
            if open.holds > 0 {
                return;
            }
            open.timer_generation += 1;
            let timer = CancellationToken::new();
            open.timer = Some(timer.clone());
            (open.entry.detach_cat_file(), open.timer_generation, timer)
        };
        let registry = self.clone();
        let ctx = self.deps.ctx.detached();
        self.deps.ctx.spawn("git linger", async move {
            if let Some(session) = session {
                session.close().await;
            }
            tokio::select! {
                // The backend is closing: `close` tears the entry down.
                () = ctx.cancelled() => return Ok(()),
                () = timer.cancelled() => return Ok(()),
                () = tokio::time::sleep(registry.deps.linger) => {}
            }
            registry.expire(&repo_id, generation).await;
            Ok(())
        });
    }

    async fn expire(&self, repo_id: &str, generation: u64) {
        let expired = {
            let mut state = lock(&self.state);
            // A hold taken since the timer woke wins.
            let due = state
                .open
                .get(repo_id)
                .is_some_and(|open| open.holds == 0 && open.timer_generation == generation);
            due.then(|| state.open.remove(repo_id)).flatten()
        };
        if let Some(open) = expired {
            open.entry.teardown().await;
        }
    }

    /// Whether the repository has a holder; a lingering one has none.
    pub fn is_open(&self, repo_id: &str) -> bool {
        lock(&self.state)
            .open
            .get(repo_id)
            .is_some_and(|open| open.holds > 0)
    }

    /// How many repositories have a holder.
    pub fn held(&self) -> usize {
        lock(&self.state)
            .open
            .values()
            .filter(|open| open.holds > 0)
            .count()
    }

    /// Tears every entry down. Later holds are refused.
    pub async fn close(&self) {
        let open = {
            let mut state = lock(&self.state);
            if std::mem::replace(&mut state.closed, true) {
                return;
            }
            std::mem::take(&mut state.open)
        };
        for open in open.into_values() {
            if let Some(timer) = &open.timer {
                timer.cancel();
            }
            open.entry.teardown().await;
        }
        for extension in &self.deps.extensions {
            extension.closed();
        }
    }
}
