//! `CodeWorkspaceService`: the repository list and what is read from and saved into each.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use futures_util::stream::{self, StreamExt as _};
use kira_base::palette;
use kira_files::{FileError, Kind, Service as Files};
use kira_messages::messages::catalog::backend as messages;
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_svc_gitclient::{Call, Discovery, Runner, resolve_head, worktree_identity};
use kira_svc_oplog::Origin;
use kira_svc_settings::SettingsService;
use kira_svc_store::Db;
use kira_wire::bridge::*;
use kira_wire::channels::ADETASK_REPOS;
use kira_wire::codeworkspace::{DiffContent, EditContent, FileContent};
use kira_wire::model::CodeRepo;

use crate::diff::{DiffGate, closed, read_diff};
use crate::edit::{EditError, read_for_edit, write_file};
use crate::import::{ImportError, ImportOptions, import};
use crate::read::read_file_if;
use crate::repos::{RepoStore, StoreError};
use crate::sessions::{Session, Workspaces};

/// Git runs in this many repositories at once.
const AT_ONCE: usize = 4;

pub struct Deps {
    pub db: Db,
    pub settings: Arc<SettingsService>,
    pub discovery: Arc<Discovery>,
    pub runner: Arc<dyn Runner>,
    /// Told after each change of the list, besides the windows.
    pub repos_changed: Arc<dyn Fn() + Send + Sync>,
}

pub struct CodeWorkspaceService {
    repos: RepoStore,
    workspaces: Workspaces,
    settings: Arc<SettingsService>,
    discovery: Arc<Discovery>,
    runner: Arc<dyn Runner>,
    repos_changed: Arc<dyn Fn() + Send + Sync>,
}

fn message(code: &str, text: kira_messages::message::Message) -> ServiceError {
    ServiceError::text(code, text.text())
}

fn internal(why: impl ToString) -> ServiceError {
    ServiceError::new(codes::INTERNAL, why.to_string())
}

/// A row that is gone has its own text.
fn stored(error: StoreError) -> ServiceError {
    match error {
        StoreError::NotFound => message(
            codes::NOT_FOUND,
            messages::SPACE_CODE_WORKSPACE_REPO_NOT_FOUND_BODY,
        ),
        other => other.into(),
    }
}

fn required(value: &str, field: &str) -> Result<(), ServiceError> {
    if value.is_empty() {
        return Err(ServiceError::required(field));
    }
    Ok(())
}

fn save_refused(error: EditError) -> ServiceError {
    let (code, text) = match error {
        EditError::Conflict => (
            codes::CONFLICT,
            messages::SPACE_CODE_WORKSPACE_FILE_CHANGED_BODY,
        ),
        EditError::TooLarge => (
            codes::BAD_REQUEST,
            messages::SPACE_CODE_WORKSPACE_SAVE_TOO_LARGE_BODY,
        ),
        EditError::NotRegular => (
            codes::BAD_REQUEST,
            messages::SPACE_CODE_WORKSPACE_NOT_REGULAR_FILE_BODY,
        ),
        EditError::Binary => (
            codes::BAD_REQUEST,
            messages::SPACE_CODE_WORKSPACE_SAVE_BINARY_BODY,
        ),
        EditError::GitFile => (
            codes::BAD_REQUEST,
            messages::SPACE_CODE_WORKSPACE_GIT_FILE_BODY,
        ),
        EditError::File(error) if error.kind() == Kind::Unsafe => (
            codes::BAD_REQUEST,
            messages::SPACE_CODE_WORKSPACE_UNSAFE_FILE_BODY,
        ),
        EditError::File(error) => return internal(error),
    };
    message(code, text)
}

impl CodeWorkspaceService {
    pub fn new(deps: Deps) -> Arc<Self> {
        Arc::new(Self {
            repos: RepoStore::new(deps.db),
            workspaces: Workspaces::new(deps.runner.clone()),
            settings: deps.settings,
            discovery: deps.discovery,
            runner: deps.runner,
            repos_changed: deps.repos_changed,
        })
    }

    pub fn repos(&self) -> &RepoStore {
        &self.repos
    }

    pub fn workspaces(&self) -> &Workspaces {
        &self.workspaces
    }

    fn call(ctx: &Ctx) -> Call {
        Call {
            origin: Some(Origin {
                module: "files".into(),
                trigger: "user".into(),
                label: "Kira Space files".into(),
                ..Origin::default()
            }),
            ..Call::new(ctx.clone())
        }
    }

    fn changed(&self, ctx: &Ctx) {
        ctx.events().emit(ADETASK_REPOS, ());
        (self.repos_changed)();
    }

    /// `git.path` is read at each call: a stale one would run the wrong git.
    async fn git(&self, call: &Call) -> Result<PathBuf, ServiceError> {
        let configured = self.settings.current().git.git_path.clone();
        let status = self.discovery.status(call, &configured).await;
        if status.kind != "ok" {
            return Err(message(
                codes::GIT_UNAVAILABLE,
                kira_messages::messages::catalog::backend::SPACE_GITRPC_GIT_UNAVAILABLE_BODY,
            ));
        }
        Ok(status.path.into())
    }

    async fn session(&self, ctx: &Ctx, id: &str) -> Result<Arc<Session>, ServiceError> {
        let repo = self.repos.get(ctx, id).await?.ok_or(StoreError::NotFound);
        let repo = repo.map_err(stored)?;
        let git = self.git(&Self::call(ctx)).await?;
        Ok(self.workspaces.open(&repo, &git).await)
    }

    /// Runs `work` on the files of the repository `id`, after a check that `path` stays inside.
    async fn on_files<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        id: &str,
        path: &str,
        work: impl FnOnce(&Files, &str) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<T, ServiceError> {
        required(id, "id")?;
        required(path, "path")?;
        let session = self.session(ctx, id).await?;
        let path = path.to_owned();
        ctx.blocking(move || {
            let files = session.files().map_err(internal)?;
            files
                .path(Path::new(&path))
                .map_err(|error: FileError| ServiceError::contract(error.to_string()))?;
            work(&files, &path)
        })
        .await?
    }

    async fn read_file(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceReadFileArgs,
    ) -> Result<FileContent, ServiceError> {
        let known = args.if_stat;
        self.on_files(ctx, &args.id, &args.path, move |files, path| {
            Ok(read_file_if(files, path, known.as_ref())?)
        })
        .await
    }

    async fn read_file_for_edit(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceReadFileArgs,
    ) -> Result<EditContent, ServiceError> {
        self.on_files(ctx, &args.id, &args.path, |files, path| {
            Ok(read_for_edit(files, path)?)
        })
        .await
    }

    async fn write_file(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceWriteFileArgs,
    ) -> Result<CodeWorkspaceWriteResult, ServiceError> {
        let (text, base) = (args.text, args.base_hash);
        self.on_files(ctx, &args.id, &args.path, move |files, path| {
            let hash = write_file(files, path, &text, &base).map_err(save_refused)?;
            Ok(CodeWorkspaceWriteResult { hash })
        })
        .await
    }

    async fn read_diff(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceReadFileArgs,
    ) -> Result<DiffContent, ServiceError> {
        required(&args.id, "id")?;
        required(&args.path, "path")?;
        let session = self.session(ctx, &args.id).await?;
        let gate = DiffGate {
            worktree: args.if_stat,
            head_oid: args.if_head_oid,
        };
        match read_diff(ctx, &session, &args.path, gate).await {
            // Closed while it read: a clean "reopen", no failure.
            Err(_) if session.is_closed() => Err(closed()),
            result => result,
        }
    }

    async fn repo_heads(
        &self,
        ctx: &Ctx,
        ids: Vec<String>,
    ) -> Result<Vec<CodeRepoHead>, ServiceError> {
        let mut repos = self.repos.list(ctx).await?;
        if !ids.is_empty() {
            let wanted: HashSet<String> = ids.into_iter().collect();
            repos.retain(|repo| wanted.contains(&repo.id));
        }
        let call = Self::call(ctx);
        let git = self.git(&call).await?;
        let (call, git, runner) = (&call, &git, &self.runner);
        Ok(stream::iter(repos)
            .map(|repo| async move {
                let mut row = CodeRepoHead {
                    id: repo.id,
                    ..CodeRepoHead::default()
                };
                // A bare repository has no worktree, so no HEAD to show.
                if !repo.root.is_empty() {
                    match resolve_head(call, runner.as_ref(), git, Path::new(&repo.root)).await {
                        Ok(head) => row.head = Some(head),
                        Err(error) => row.error = error.to_string(),
                    }
                }
                row
            })
            .buffered(AT_ONCE)
            .collect()
            .await)
    }

    /// Groups the repositories by their common git folder. A row with a parent nests under it.
    async fn worktree_links(&self, ctx: &Ctx) -> Result<Vec<CodeRepoWorktreeLink>, ServiceError> {
        let mut repos = self.repos.list(ctx).await?;
        let call = Self::call(ctx);
        let git = self.git(&call).await?;
        // A total order, so that the anchor of a group does not move between calls.
        repos.sort_by(|a, b| {
            (a.sort_order, &a.created_at, &a.id).cmp(&(b.sort_order, &b.created_at, &b.id))
        });
        let (call, git_path, runner) = (&call, &git, &self.runner);
        let roots: Vec<String> = repos.iter().map(|repo| repo.root.clone()).collect();
        let identities: Vec<_> = stream::iter(roots)
            .map(|root| async move {
                if root.is_empty() {
                    return None;
                }
                let root = Path::new(&root);
                Some(worktree_identity(call, runner.as_ref(), git_path, root).await)
            })
            .buffered(AT_ONCE)
            .collect()
            .await;

        let mut links: Vec<_> = repos
            .iter()
            .map(|repo| CodeRepoWorktreeLink {
                id: repo.id.clone(),
                ..CodeRepoWorktreeLink::default()
            })
            .collect();
        // Per common folder: the anchor, whether it is the main worktree, and the rows.
        let mut groups: HashMap<PathBuf, (usize, bool, Vec<usize>)> = HashMap::new();
        for (at, identity) in identities.into_iter().enumerate() {
            match identity {
                None => {}
                Some(Err(error)) => links[at].error = error.to_string(),
                Some(Ok((git_dir, common_dir))) => {
                    let main = git_dir == common_dir;
                    let group = groups.entry(common_dir).or_insert((at, main, Vec::new()));
                    if main && !group.1 {
                        (group.0, group.1) = (at, true);
                    }
                    group.2.push(at);
                }
            }
        }
        for (anchor, _, rows) in groups.into_values() {
            for at in rows.into_iter().filter(|&at| at != anchor) {
                links[at].parent_id = repos[anchor].id.clone();
            }
        }
        Ok(links)
    }

    async fn import_repo(&self, ctx: &Ctx, path: &str) -> Result<CodeRepo, ServiceError> {
        required(path, "path")?;
        let call = Self::call(ctx);
        let git = self.git(&call).await?;
        let imported = import(
            ctx,
            &self.repos,
            &call,
            self.runner.as_ref(),
            &git,
            Path::new(path),
            ImportOptions::default(),
        )
        .await;
        let refused = |code, text| Err(message(code, text));
        let repo = match imported {
            Ok(repo) => repo,
            Err(ImportError::NotRepo(_)) => {
                return refused(
                    codes::BAD_REQUEST,
                    messages::SPACE_CODE_WORKSPACE_NOT_REPO_BODY,
                );
            }
            Err(ImportError::Bare) => {
                return refused(
                    codes::BAD_REQUEST,
                    messages::SPACE_CODE_WORKSPACE_BARE_REPO_BODY,
                );
            }
            // A hidden repository imported again is shown again.
            Err(ImportError::AlreadyImported {
                existing: Some(row),
                ..
            }) if row.hidden => self
                .repos
                .set_hidden(ctx, &row.id, false)
                .await
                .map_err(stored)?,
            Err(ImportError::AlreadyImported { .. }) => {
                return refused(
                    codes::ALREADY_IMPORTED,
                    messages::SPACE_CODE_WORKSPACE_ALREADY_IMPORTED_BODY,
                );
            }
            Err(ImportError::Store(error)) => return Err(stored(error)),
            Err(other @ ImportError::LinkedWorktree(_)) => return Err(internal(other)),
        };
        self.changed(ctx);
        Ok(repo)
    }

    async fn rename_repo(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceRenameArgs,
    ) -> Result<CodeRepo, ServiceError> {
        required(&args.id, "id")?;
        required(&args.name, "name")?;
        let repo = self.repos.rename(ctx, &args.id, &args.name).await?;
        self.changed(ctx);
        Ok(repo)
    }

    async fn set_color(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceSetColorArgs,
    ) -> Result<CodeRepo, ServiceError> {
        required(&args.id, "id")?;
        if !palette::valid(&args.color) {
            return Err(ServiceError::contract("invalid colour"));
        }
        let set = self.repos.set_color(ctx, &args.id, &args.color).await;
        let repo = set.map_err(stored)?;
        self.changed(ctx);
        Ok(repo)
    }

    /// # Errors
    ///
    /// When the repository cannot be written.
    pub async fn set_hidden(
        &self,
        ctx: &Ctx,
        args: CodeWorkspaceSetHiddenArgs,
    ) -> Result<CodeRepo, ServiceError> {
        required(&args.id, "id")?;
        let set = self.repos.set_hidden(ctx, &args.id, args.hidden).await;
        let repo = set.map_err(stored)?;
        self.changed(ctx);
        Ok(repo)
    }

    async fn reorder(&self, ctx: &Ctx, ids: Vec<String>) -> Result<Vec<CodeRepo>, ServiceError> {
        if ids.is_empty() {
            return Err(ServiceError::required("ids"));
        }
        let mut seen = HashSet::new();
        if !ids.iter().all(|id| seen.insert(id)) {
            return Err(ServiceError::contract("ids must be unique"));
        }
        let list = self.repos.reorder(ctx, ids).await?;
        self.changed(ctx);
        Ok(list)
    }

    /// # Errors
    ///
    /// When the repository cannot be written.
    pub async fn remove_repo(&self, ctx: &Ctx, id: &str) -> Result<(), ServiceError> {
        required(id, "id")?;
        self.repos.remove(ctx, id).await?;
        self.workspaces.close(id).await;
        self.changed(ctx);
        Ok(())
    }
}

impl Service for CodeWorkspaceService {
    fn name(&self) -> &'static str {
        "codeworkspace"
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.workspaces.close_all().await })
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            CODE_WORKSPACE_SERVICE_LIST_REPOS,
            |service: Arc<Self>, ctx, _| async move { Ok(service.repos.list(&ctx).await?) },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_REPO_HEADS,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.repo_heads(&ctx, args.ids).await
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_REPO_WORKTREE_LINKS,
            |service: Arc<Self>, ctx, _| async move { service.worktree_links(&ctx).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_IMPORT_REPO,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.import_repo(&ctx, &args.path).await
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_RENAME_REPO,
            |service: Arc<Self>, ctx, (args,)| async move { service.rename_repo(&ctx, args).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_SET_REPO_COLOR,
            |service: Arc<Self>, ctx, (args,)| async move { service.set_color(&ctx, args).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_REORDER_REPOS,
            |service: Arc<Self>, ctx, (args,)| async move { service.reorder(&ctx, args.ids).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_OPEN_WORKSPACE,
            |service: Arc<Self>, ctx, (args,)| async move {
                required(&args.id, "id")?;
                service.session(&ctx, &args.id).await.map(drop)
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_CLOSE_WORKSPACE,
            |service: Arc<Self>, _, (args,)| async move {
                required(&args.id, "id")?;
                service.workspaces.close(&args.id).await;
                Ok(())
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_SHUTDOWN,
            |service: Arc<Self>, _, _| async move {
                service.workspaces.close_all().await;
                Ok(())
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_READ_FILE,
            |service: Arc<Self>, ctx, (args,)| async move { service.read_file(&ctx, args).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_READ_FILE_FOR_EDIT,
            |service: Arc<Self>, ctx, (args,)| async move {
                service.read_file_for_edit(&ctx, args).await
            },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_WRITE_FILE,
            |service: Arc<Self>, ctx, (args,)| async move { service.write_file(&ctx, args).await },
        );
        to.method(
            CODE_WORKSPACE_SERVICE_READ_DIFF,
            |service: Arc<Self>, ctx, (args,)| async move { service.read_diff(&ctx, args).await },
        );
    }
}
