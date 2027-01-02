//! `ConfigSyncService`: the shared repository, what a pull would change, and the pull.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use jiff::Timestamp;
use kira_base::previews::{Previews, token};
use kira_git_porcelain::path::clean_nfc;
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend::SpaceConfigSyncGateLiteralCredentialBody;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError, codes};
use kira_svc_gitcred::GitCredentialService;
use kira_wire::bridge::{
    CONFIG_SYNC_SERVICE_APPLY, CONFIG_SYNC_SERVICE_CLOSE_REVIEW, CONFIG_SYNC_SERVICE_DISMISS,
    CONFIG_SYNC_SERVICE_FETCH_NOW, CONFIG_SYNC_SERVICE_IS_REVIEW_WINDOW,
    CONFIG_SYNC_SERVICE_OPEN_REVIEW, CONFIG_SYNC_SERVICE_PREVIEW, CONFIG_SYNC_SERVICE_REMOVE_REPO,
    CONFIG_SYNC_SERVICE_REPO_SHARED_TEXT, CONFIG_SYNC_SERVICE_SET_DEACTIVATED,
    CONFIG_SYNC_SERVICE_SET_FETCH_MINUTES, CONFIG_SYNC_SERVICE_SET_MODE,
    CONFIG_SYNC_SERVICE_SET_REPO, CONFIG_SYNC_SERVICE_STATUS, ConfigSyncWindowArgs,
};
use kira_wire::channels::CONFIG_SYNC_CHANGED;
use kira_wire::configsync::{ApplyResult, ModuleInfo, Preview, Problem, Status};
use kira_wire::hostcall::WindowTitleArgs;

use crate::address::{valid_branch, valid_repo_url};
use crate::apply::{self, Write};
use crate::coalesce::Coalesce;
use crate::error::{ErrorKind, SyncError};
use crate::mirror::{Failure, Git, Mirror};
use crate::modules::{SYNC_MODULES, modes_of, syncable_file, valid_mode};
use crate::plan::{Checks, Env, build_plan};
use crate::repos::{RepoFiles, RepoSet};
use crate::rows::{Plan, preview};
use crate::schedule::Schedule;
use crate::settings::{self, DEFAULT_BRANCH, Repo, Settings, sync_dir};
use crate::state::{self, State};
use crate::tree::SharedTree;

/// Starts every key of the review window; the window list never restores such a key.
const REVIEW_KEY_PREFIX: &str = "configsync-";
const START_DELAY: Duration = Duration::from_secs(60);

/// The one window that shows a pull before it happens.
pub trait ReviewWindows: Send + Sync {
    /// Shows the window; false when there is none.
    fn focus(&self, key: String) -> BoxFuture<'static, bool>;
    fn open(&self, key: String) -> BoxFuture<'static, ()>;
    fn close(&self, key: String) -> BoxFuture<'static, ()>;
}

pub struct Options {
    pub home: PathBuf,
    pub git: Git,
    /// Puts git's prompts to the window that asked for a fetch.
    pub credentials: Arc<GitCredentialService>,
    pub checks: Arc<dyn Checks>,
    /// `None` leaves module `repos` inert.
    pub repos: Option<Arc<dyn RepoFiles>>,
    /// Writes a config file during an apply.
    pub write: Arc<dyn Write>,
    pub windows: Arc<dyn ReviewWindows>,
    /// Called after an apply, before the windows hear of it. Blocks.
    pub applied: Box<dyn Fn() + Send + Sync>,
    /// From the start to the first background fetch.
    pub start_delay: Option<Duration>,
}

#[derive(Default)]
pub(crate) struct Inner {
    loaded: bool,
    pub settings: Settings,
    pub state: State,
    changes: usize,
    /// Units and deactivated units by module.
    counts: BTreeMap<String, (i64, i64)>,
    pub fetching: bool,
    interrupted: bool,
    previews: Previews<Arc<Plan>>,
}

impl Inner {
    fn forget(&mut self) {
        *self = Self {
            loaded: true,
            interrupted: self.interrupted,
            ..Self::default()
        };
    }
}

pub struct ConfigSyncService {
    home: PathBuf,
    pub(crate) mirror: Mirror,
    pub(crate) credentials: Arc<GitCredentialService>,
    checks: Arc<dyn Checks>,
    repos: Option<Arc<dyn RepoFiles>>,
    write: Arc<dyn Write>,
    windows: Arc<dyn ReviewWindows>,
    applied: Box<dyn Fn() + Send + Sync>,
    pub(crate) start_delay: Duration,
    /// Held while config files and `.sync` are read or written; only inside blocking work.
    files: Mutex<()>,
    /// Held for one fetch.
    pub(crate) fetch: tokio::sync::Mutex<()>,
    /// Held briefly.
    inner: Mutex<Inner>,
    pub(crate) timer: tokio::sync::watch::Sender<Option<Duration>>,
    pub(crate) schedule: Mutex<Schedule>,
    refreshes: Arc<Coalesce>,
    review: tokio::sync::Mutex<String>,
    pub(crate) ctx: OnceLock<Ctx>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn refused(kind: ErrorKind, message: kira_messages::message::Message) -> SyncError {
    SyncError::new(kind, message)
}

fn not_configured() -> SyncError {
    refused(
        ErrorKind::NotFound,
        catalog::SPACE_CONFIG_SYNC_NOT_CONFIGURED_BODY,
    )
}

fn interrupted() -> SyncError {
    refused(
        ErrorKind::Conflict,
        catalog::SPACE_CONFIG_SYNC_INTERRUPTED_BODY,
    )
}

fn fail(error: SyncError) -> ServiceError {
    let code = match error.kind {
        ErrorKind::BadRequest => codes::BAD_REQUEST,
        ErrorKind::NotFound => codes::NOT_FOUND,
        ErrorKind::Conflict => codes::CONFLICT,
        ErrorKind::Internal => codes::INTERNAL,
    };
    match (error.kind, error.cause) {
        (ErrorKind::Internal, Some(cause)) => {
            ServiceError::new(code, format!("{}: {cause}", error.message))
        }
        _ => ServiceError::new(code, error.message),
    }
}

impl ConfigSyncService {
    pub fn new(options: Options) -> Arc<Self> {
        Arc::new(Self {
            mirror: Mirror::new(&options.home, options.git),
            home: options.home,
            credentials: options.credentials,
            checks: options.checks,
            repos: options.repos,
            write: options.write,
            windows: options.windows,
            applied: options.applied,
            start_delay: options.start_delay.unwrap_or(START_DELAY),
            files: Mutex::default(),
            fetch: tokio::sync::Mutex::default(),
            inner: Mutex::default(),
            timer: tokio::sync::watch::Sender::default(),
            schedule: Mutex::default(),
            refreshes: Arc::default(),
            review: tokio::sync::Mutex::default(),
            ctx: OnceLock::new(),
        })
    }

    /// The state, read from disk on first use. Blocks then.
    pub(crate) fn loaded(&self) -> MutexGuard<'_, Inner> {
        let mut inner = lock(&self.inner);
        if !inner.loaded {
            match settings::load(&self.home) {
                Ok(settings) => {
                    inner.settings = settings;
                    inner.state = state::load(&self.home);
                }
                Err(message) => {
                    inner.state.problem = Some(Problem {
                        kind: "settings".to_owned(),
                        message,
                    });
                }
            }
            inner.loaded = true;
        }
        inner
    }

    /// Runs `work` where it may block.
    pub(crate) async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        ctx: &Ctx,
        work: impl FnOnce(&Self) -> Result<T, SyncError> + Send + 'static,
    ) -> Result<T, ServiceError> {
        let this = self.clone();
        ctx.blocking(move || work(&this)).await?.map_err(fail)
    }

    fn check_journal(&self) -> bool {
        let stopped = apply::interrupted(&self.home);
        lock(&self.inner).interrupted = stopped;
        stopped
    }

    fn status_of(inner: &Inner) -> Status {
        let mut status = Status {
            problem: inner.state.problem.clone(),
            fetching: inner.fetching,
            ..Status::default()
        };
        if inner.interrupted {
            status.problem = Some(Problem {
                kind: "interrupted".to_owned(),
                message: catalog::SPACE_CONFIG_SYNC_INTERRUPTED_BODY
                    .text()
                    .to_owned(),
            });
        }
        let (settings, state) = (&inner.settings, &inner.state);
        let Some(repo) = &settings.repo else {
            return status;
        };
        status.configured = true;
        status.url.clone_from(&repo.url);
        settings.branch().clone_into(&mut status.branch);
        status.fetch_minutes = settings.minutes();
        status.fetched.clone_from(&state.fetched);
        status.applied.clone_from(&state.applied);
        status.fetched_at.clone_from(&state.fetched_at);
        status.applied_at.clone_from(&state.applied_at);
        status.changes = i64::try_from(inner.changes).unwrap_or(i64::MAX);
        status.available = !state.fetched.is_empty()
            && state.fetched != state.applied
            && inner.changes > 0
            && state.problem.as_ref().is_none_or(|p| p.kind != "manifest");
        status.show_toast = status.available && state.dismissed != state.fetched;
        status.modules = SYNC_MODULES
            .iter()
            .filter(|module| state.manifest.iter().any(|listed| listed == *module))
            .map(|&module| {
                let (units, deactivated) = inner.counts.get(module).copied().unwrap_or_default();
                ModuleInfo {
                    name: module.to_owned(),
                    mode: settings.mode(module).to_owned(),
                    modes: modes_of(module)
                        .iter()
                        .map(|&mode| mode.to_owned())
                        .collect(),
                    units,
                    deactivated,
                }
            })
            .collect();
        status
    }

    pub(crate) async fn status(self: &Arc<Self>, ctx: &Ctx) -> Result<Status, ServiceError> {
        self.blocking(ctx, |this| Ok(Self::status_of(&this.loaded())))
            .await
    }

    /// Tells the windows how things stand.
    pub(crate) async fn emit(self: &Arc<Self>, ctx: &Ctx) -> Result<Status, ServiceError> {
        let status = self.status(ctx).await?;
        ctx.events().emit(CONFIG_SYNC_CHANGED, status.clone());
        Ok(status)
    }

    fn env(&self) -> Env<'_> {
        Env {
            home: &self.home,
            checks: &*self.checks,
            repos: self.repos.as_deref(),
        }
    }

    /// The registered repositories by origin.
    pub(crate) async fn repo_set(self: &Arc<Self>, ctx: &Ctx) -> Result<RepoSet, ServiceError> {
        let Some(repos) = self.repos.clone() else {
            return Ok(RepoSet::default());
        };
        let targets = ctx.blocking(move || repos.targets()).await?;
        let mut found = BTreeMap::new();
        for target in &targets {
            let origins = self.mirror.origins(ctx, &target.repo_id).await;
            found.insert(target.repo_id.clone(), origins);
        }
        Ok(RepoSet::new(targets, &|id| {
            found.get(id).cloned().unwrap_or_default()
        }))
    }

    fn save_state(&self, inner: &Inner) {
        if let Err(error) = state::save(&self.home, &inner.state) {
            tracing::warn!(scope = "configsync", %error, "save the sync state");
        }
    }

    fn set_problem(&self, problem: Problem) {
        let mut inner = lock(&self.inner);
        if problem.kind == "manifest" {
            inner.changes = 0;
        }
        inner.state.problem = Some(problem);
        self.save_state(&inner);
    }

    /// Counts what a pull of `tree` would change. The files lock is held.
    fn count(&self, tree: &SharedTree, repo_set: &RepoSet) {
        let settings = lock(&self.inner).settings.clone();
        let plan = match build_plan(&self.env(), tree, &settings, repo_set) {
            Ok(plan) => plan,
            Err(message) => {
                self.set_problem(Problem {
                    kind: "git".to_owned(),
                    message,
                });
                return;
            }
        };
        let mut counts: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for row in plan.rows() {
            let (units, deactivated) = counts.entry(row.module).or_default();
            *units += 1;
            if row.deactivated {
                *deactivated += 1;
            }
        }
        let mut inner = lock(&self.inner);
        inner.changes = plan.changes();
        inner.counts = counts;
        inner.state.manifest.clone_from(&tree.modules);
        self.save_state(&inner);
    }

    /// The address and commit a tree read is for, when there is one.
    fn target(&self) -> Option<(String, String)> {
        let inner = self.loaded();
        let repo = inner.settings.repo.as_ref()?;
        (!inner.state.fetched.is_empty()).then(|| (repo.url.clone(), inner.state.fetched.clone()))
    }

    /// Records what came of reading `commit`. A newer fetch or another repository wins.
    pub(crate) fn settle(
        &self,
        target: &(String, String),
        tree: Result<SharedTree, Failure>,
        repo_set: &RepoSet,
    ) {
        let _files = lock(&self.files);
        if self.target().as_ref() != Some(target) {
            return;
        }
        match tree {
            Ok(tree) => self.count(&tree, repo_set),
            Err(failure) => self.set_problem(failure.problem),
        }
    }

    /// Records a fetch that worked: the commit, its modules and what it changes.
    pub(crate) fn fetched(&self, url: &str, tree: &SharedTree, repo_set: &RepoSet, now: Timestamp) {
        let _files = lock(&self.files);
        {
            let mut inner = self.loaded();
            if inner
                .settings
                .repo
                .as_ref()
                .is_none_or(|repo| repo.url != url)
            {
                return;
            }
            inner.state.fetched.clone_from(&tree.commit);
            inner.state.fetched_at = now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
            inner.state.problem = None;
            inner.state.manifest.clone_from(&tree.modules);
            self.save_state(&inner);
        }
        self.count(tree, repo_set);
    }

    pub(crate) fn fetch_failed(&self, problem: Problem) {
        let _files = lock(&self.files);
        drop(self.loaded());
        self.set_problem(problem);
    }

    /// Reads the fetched commit again and counts what it changes.
    async fn refresh(self: &Arc<Self>, ctx: &Ctx) -> Result<(), ServiceError> {
        let Some(target) = self.blocking(ctx, |this| Ok(this.target())).await? else {
            return Ok(());
        };
        let tree = self.mirror.read_tree(ctx, &target.1, &target.0).await;
        let repo_set = self.repo_set(ctx).await?;
        self.blocking(ctx, move |this| {
            this.settle(&target, tree, &repo_set);
            Ok(())
        })
        .await
    }

    async fn refresh_pass(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        let due = self
            .blocking(&ctx, |this| {
                let configured = this.loaded().settings.repo.is_some();
                Ok(configured && !this.check_journal())
            })
            .await?;
        if due {
            self.refresh(&ctx).await?;
            self.emit(&ctx).await?;
        }
        Ok(())
    }

    /// Counts the changes again after the registered repositories moved. Never blocks; a burst of
    /// calls gives at most two passes.
    pub fn refresh_async(self: &Arc<Self>) {
        let Some(ctx) = self.ctx.get() else { return };
        let this = self.clone();
        self.refreshes
            .request(ctx, "configsync-refresh", move |ctx| {
                let this = this.clone();
                async move {
                    if let Err(error) = this.refresh_pass(ctx).await {
                        tracing::warn!(scope = "configsync", code = %error.code, "refresh");
                    }
                }
            });
    }

    async fn set_repo(
        self: &Arc<Self>,
        ctx: &Ctx,
        url: String,
        branch: String,
        window_key: String,
    ) -> Result<Status, ServiceError> {
        let url = url.trim().to_owned();
        let mut branch = branch.trim().to_owned();
        if branch.is_empty() {
            DEFAULT_BRANCH.clone_into(&mut branch);
        }
        if !valid_repo_url(&url) {
            let message = catalog::SPACE_CONFIG_SYNC_URL_INVALID_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        }
        if !valid_branch(&branch) {
            let message = catalog::SPACE_CONFIG_SYNC_BRANCH_INVALID_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        }
        {
            let _fetch = self.fetch.lock().await;
            self.blocking(ctx, move |this| {
                let _files = lock(&this.files);
                let mut inner = this.loaded();
                let same = inner
                    .settings
                    .repo
                    .as_ref()
                    .is_some_and(|repo| repo.url == url)
                    && inner.settings.branch() == branch;
                if same {
                    return Ok(());
                }
                this.remove_sync_folder()?;
                inner.forget();
                inner.settings.repo = Some(Repo { url, branch });
                settings::save(&this.home, &inner.settings).map_err(SyncError::internal)
            })
            .await?;
        }
        self.fetch_now(ctx, window_key).await
    }

    fn remove_sync_folder(&self) -> Result<(), SyncError> {
        kira_files::Service::host()
            .remove_all(&sync_dir(&self.home))
            .map_err(SyncError::internal)
    }

    /// Forgets the mirror, base, state and settings. Applied files stay local.
    async fn remove_repo(self: &Arc<Self>, ctx: &Ctx) -> Result<Status, ServiceError> {
        let _fetch = self.fetch.lock().await;
        self.disarm();
        self.blocking(ctx, |this| {
            let _files = lock(&this.files);
            let mut inner = this.loaded();
            this.remove_sync_folder()?;
            inner.forget();
            Ok(())
        })
        .await?;
        self.emit(ctx).await
    }

    /// Changes the settings of a configured repository and counts again.
    async fn mutate(
        self: &Arc<Self>,
        ctx: &Ctx,
        change: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> Result<Status, ServiceError> {
        self.blocking(ctx, move |this| {
            let _files = lock(&this.files);
            let mut inner = this.loaded();
            if inner.settings.repo.is_none() {
                return Err(not_configured());
            }
            let mut next = inner.settings.clone();
            change(&mut next);
            settings::save(&this.home, &next).map_err(SyncError::internal)?;
            inner.settings = next;
            inner.previews.clear();
            Ok(())
        })
        .await?;
        self.refresh(ctx).await?;
        self.emit(ctx).await
    }

    async fn set_fetch_minutes(
        self: &Arc<Self>,
        ctx: &Ctx,
        minutes: i64,
    ) -> Result<Status, ServiceError> {
        let allowed = settings::MIN_FETCH_MINUTES..=settings::MAX_FETCH_MINUTES;
        if minutes != 0 && !allowed.contains(&minutes) {
            let message = catalog::SPACE_CONFIG_SYNC_INTERVAL_INVALID_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        }
        let status = self
            .mutate(ctx, move |settings| settings.fetch_minutes = Some(minutes))
            .await?;
        match u64::try_from(minutes).ok().filter(|&n| n > 0) {
            Some(minutes) => self.arm(Duration::from_secs(minutes * 60)),
            None => self.disarm(),
        }
        Ok(status)
    }

    async fn set_mode(
        self: &Arc<Self>,
        ctx: &Ctx,
        module: String,
        mode: String,
    ) -> Result<Status, ServiceError> {
        if !valid_mode(&module, &mode) {
            let message = catalog::SPACE_CONFIG_SYNC_MODE_INVALID_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        }
        self.mutate(ctx, move |settings| {
            settings.modules.insert(module, mode);
        })
        .await
    }

    /// Marks a shared unit (`file`, or `file#entry`) as never applied here, or clears it.
    async fn set_deactivated(
        self: &Arc<Self>,
        ctx: &Ctx,
        module: String,
        unit: String,
        off: bool,
    ) -> Result<Status, ServiceError> {
        let file = unit.split_once('#').map_or(unit.as_str(), |(file, _)| file);
        if !SYNC_MODULES.contains(&module.as_str()) || !syncable_file(&module, file) {
            let message = catalog::SPACE_CONFIG_SYNC_UNIT_INVALID_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        }
        self.mutate(ctx, move |settings| {
            let list = settings.deactivated.entry(module).or_default();
            list.retain(|known| *known != unit);
            if off {
                list.push(unit);
            }
        })
        .await
    }

    /// Hides the toast for commit `sha` until the next new commit.
    async fn dismiss(self: &Arc<Self>, ctx: &Ctx, sha: String) -> Result<Status, ServiceError> {
        self.blocking(ctx, move |this| {
            let mut inner = this.loaded();
            if inner.settings.repo.is_none() {
                return Err(not_configured());
            }
            inner.state.dismissed = sha;
            state::save(&this.home, &inner.state).map_err(SyncError::internal)
        })
        .await?;
        self.emit(ctx).await
    }

    fn refuse_journal(&self) -> Result<(), SyncError> {
        if self.check_journal() {
            return Err(interrupted());
        }
        Ok(())
    }

    async fn preview(self: &Arc<Self>, ctx: &Ctx) -> Result<Preview, ServiceError> {
        let target = self
            .blocking(ctx, |this| {
                this.refuse_journal()?;
                if this.loaded().settings.repo.is_none() {
                    return Err(not_configured());
                }
                this.target().ok_or_else(|| {
                    refused(
                        ErrorKind::NotFound,
                        catalog::SPACE_CONFIG_SYNC_NOTHING_FETCHED_BODY,
                    )
                })
            })
            .await?;
        let tree = self
            .mirror
            .read_tree(ctx, &target.1, &target.0)
            .await
            .map_err(|failure| {
                let Problem { kind, message } = failure.problem;
                fail(SyncError::internal(format!("{kind}: {message}")))
            })?;
        let repo_set = self.repo_set(ctx).await?;
        let now = ctx.clock().now().timestamp();
        self.blocking(ctx, move |this| {
            let _files = lock(&this.files);
            this.refuse_journal()?;
            let settings = this.loaded().settings.clone();
            let env = this.env();
            let plan =
                build_plan(&env, &tree, &settings, &repo_set).map_err(SyncError::internal)?;
            let token = token().map_err(SyncError::internal)?;
            let out = preview(&env, &plan, token.clone(), now.as_millisecond());
            lock(&this.inner).previews.add(token, now, Arc::new(plan));
            Ok(out)
        })
        .await
    }

    async fn apply(
        self: &Arc<Self>,
        ctx: &Ctx,
        token: String,
        choices: BTreeMap<String, String>,
    ) -> Result<ApplyResult, ServiceError> {
        let repo_set = self.repo_set(ctx).await?;
        let now = ctx.clock().now().timestamp();
        let done = self
            .blocking(ctx, move |this| {
                let _files = lock(&this.files);
                this.refuse_journal()?;
                let (plan, fetched) = {
                    let mut inner = this.loaded();
                    let plan = inner.previews.take(&token, now).ok_or_else(|| {
                        refused(
                            ErrorKind::NotFound,
                            catalog::SPACE_CONFIG_SYNC_PREVIEW_EXPIRED_BODY,
                        )
                    })?;
                    (plan, inner.state.fetched.clone())
                };
                let env = this.env();
                apply::verify(&env, &plan, &fetched, &repo_set)?;
                let out = apply::apply(&env, &*this.write, &plan, &choices, now);
                if out.is_err() {
                    this.check_journal();
                    return Ok(Err(out));
                }
                lock(&this.inner).state = state::load(&this.home);
                (this.applied)();
                Ok(Ok(out))
            })
            .await?;
        match done {
            Ok(out) => {
                self.refresh(ctx).await?;
                self.emit(ctx).await?;
                out.map_err(fail)
            }
            Err(out) => {
                self.emit(ctx).await?;
                out.map_err(fail)
            }
        }
    }

    /// The shared repos file of a registered repository: its https origin and the shared keys.
    async fn repo_shared_text(
        self: &Arc<Self>,
        ctx: &Ctx,
        path: String,
    ) -> Result<String, ServiceError> {
        let unknown = || {
            fail(refused(
                ErrorKind::NotFound,
                catalog::SPACE_CONFIG_SYNC_REPO_NOT_FOUND_BODY,
            ))
        };
        let Some(repos) = self.repos.clone() else {
            return Err(unknown());
        };
        let id = String::from_utf8_lossy(&clean_nfc(path.as_bytes())).into_owned();
        let listed = repos.clone();
        let targets = ctx.blocking(move || listed.targets()).await?;
        if !targets.iter().any(|target| target.repo_id == id) {
            return Err(unknown());
        }
        let origins = self.mirror.origins(ctx, &id).await;
        let Some(key) = origins.keys.first().filter(|_| origins.single) else {
            let message = catalog::SPACE_CONFIG_SYNC_REPO_SYNC_NO_ORIGIN_BODY;
            return Err(fail(refused(ErrorKind::BadRequest, message)));
        };
        let origin = format!("https://{key}");
        self.blocking(ctx, move |_| {
            let text = repos
                .shared_text(&id, &origin)
                .map_err(SyncError::internal)?;
            let text = String::from_utf8(text).map_err(SyncError::internal)?;
            // The gate of the import side: the user commits this text to a shared repository.
            if let Some(at) = crate::gate::shared_credential_at(&text) {
                let message = SpaceConfigSyncGateLiteralCredentialBody { at: &at };
                return Err(SyncError::with_text(
                    ErrorKind::BadRequest,
                    "backend.space.configSync.gate.literalCredential.body",
                    message.to_string(),
                ));
            }
            Ok(text)
        })
        .await
    }

    /// Opens the review window, or shows the one already open.
    async fn open_review(self: &Arc<Self>, ctx: &Ctx) -> Result<(), ServiceError> {
        let mut review = self.review.lock().await;
        if !review.is_empty() && self.windows.focus(review.clone()).await {
            return Ok(());
        }
        *review = format!("{REVIEW_KEY_PREFIX}{}", kira_base::ids::new_id());
        self.windows.open(review.clone()).await;
        let args = WindowTitleArgs {
            key: review.clone(),
            title: catalog::SPACE_CONFIG_SYNC_WINDOW_TITLE.text().to_owned(),
        };
        let titled = ctx
            .host()
            .call("window.setTitle", move |host| host.window_set_title(args))
            .await;
        if let Err(error) = titled {
            tracing::warn!(scope = "configsync", code = %error.code, "title the review window");
        }
        Ok(())
    }

    async fn close_review(&self) -> Result<(), ServiceError> {
        let review = self.review.lock().await;
        if !review.is_empty() {
            self.windows.close(review.clone()).await;
        }
        Ok(())
    }

    async fn run(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        self.ctx.set(ctx.clone()).ok();
        let configured = self
            .blocking(&ctx, |this| {
                let configured = this.loaded().settings.repo.is_some();
                this.check_journal();
                Ok(configured)
            })
            .await?;
        self.spawn_timer(&ctx);
        if configured {
            self.refresh(&ctx).await?;
            self.arm(self.start_delay);
        }
        Ok(())
    }

    /// Whether `window_key` is the review window's.
    fn is_review_window(args: &ConfigSyncWindowArgs) -> Result<bool, ServiceError> {
        if args.window_key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        Ok(args.window_key.starts_with(REVIEW_KEY_PREFIX))
    }
}

impl Service for ConfigSyncService {
    fn name(&self) -> &'static str {
        "ConfigSyncService"
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(self.run(ctx))
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            CONFIG_SYNC_SERVICE_STATUS,
            |service: Arc<Self>, ctx, _| async move { service.status(&ctx).await },
        );
        to.method(
            CONFIG_SYNC_SERVICE_SET_REPO,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .set_repo(&ctx, args.url, args.branch, args.window_key)
                    .await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_REMOVE_REPO,
            |service: Arc<Self>, ctx, _| async move { service.remove_repo(&ctx).await },
        );
        to.method(
            CONFIG_SYNC_SERVICE_SET_FETCH_MINUTES,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.set_fetch_minutes(&ctx, args.minutes).await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_SET_MODE,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.set_mode(&ctx, args.module, args.mode).await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_SET_DEACTIVATED,
            |service: Arc<Self>, ctx, (args,)| async move {
                service
                    .set_deactivated(&ctx, args.module, args.unit, args.off)
                    .await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_FETCH_NOW,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.fetch_now(&ctx, args.window_key).await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_PREVIEW,
            |service: Arc<Self>, ctx, _| async move { service.preview(&ctx).await },
        );
        to.method(
            CONFIG_SYNC_SERVICE_APPLY,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.apply(&ctx, args.token, args.choices).await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_DISMISS,
            |service: Arc<Self>, ctx, (args,)| async move { service.dismiss(&ctx, args.sha).await },
        );
        to.method(
            CONFIG_SYNC_SERVICE_REPO_SHARED_TEXT,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.repo_shared_text(&ctx, args.path).await
            },
        );
        to.method(
            CONFIG_SYNC_SERVICE_IS_REVIEW_WINDOW,
            |_: Arc<Self>, _, (args,)| async move { Self::is_review_window(&args) },
        );
        to.method(
            CONFIG_SYNC_SERVICE_OPEN_REVIEW,
            |service: Arc<Self>, ctx, _| async move { service.open_review(&ctx).await },
        );
        to.method(
            CONFIG_SYNC_SERVICE_CLOSE_REVIEW,
            |service: Arc<Self>, _, _| async move { service.close_review().await },
        );
    }
}
