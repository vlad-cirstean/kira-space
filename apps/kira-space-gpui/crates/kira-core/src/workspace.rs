//! Which repository a window works in. A workspace key is a repository id, the general slot, the
//! files window's slot or a module id.

use std::rc::Rc;

use gpui::{App, Context, Entity, Subscription};
use kira_query::client;
use kira_wire::bridge::{self, CodeWorkspaceIdArgs};

use crate::log;
use crate::mode::{ModeStore, is_mode};
use crate::persisted::Persisted;
use crate::repos::{CodeRepos, ReposListed};
use crate::stores::Shared;
use crate::tabs::store::{TabsEvent, TabsStore};
use crate::windows::{WindowIdentity, WindowRole};

/// The one slot that is not a repository: an unscoped terminal, and the state before any
/// repository opened.
pub const GENERAL_WORKSPACE: &str = "__general__";

/// The files window's one slot; never a repository id.
pub const FILES_WORKSPACE: &str = "__files__";

/// True for a repository's workspace only.
pub fn is_repo_workspace(key: &str) -> bool {
    key != GENERAL_WORKSPACE && key != FILES_WORKSPACE && !is_mode(key)
}

/// The repository of a workspace key; `None` for the general slot.
pub fn repo_id_of_workspace(key: &str) -> Option<&str> {
    (key != GENERAL_WORKSPACE).then_some(key)
}

/// What closing a repository workspace frees outside the tabs: its git transport and the kept
/// review state.
pub trait RepoRelease {
    fn release(&self, repo_id: &str, cx: &mut App);
}

impl RepoRelease for Vec<Rc<dyn RepoRelease>> {
    fn release(&self, repo_id: &str, cx: &mut App) {
        for one in self {
            one.release(repo_id, cx);
        }
    }
}

fn last_repo_key(window_key: &str) -> String {
    format!("kira.space.lastRepo.{window_key}")
}

/// Tells the backend the window now shows the repository.
fn tell_opened(repo_id: &str, cx: &mut App) {
    log::fire(
        client::call(
            bridge::CODE_WORKSPACE_SERVICE_OPEN_WORKSPACE,
            (CodeWorkspaceIdArgs {
                id: repo_id.to_owned(),
            },),
            cx,
        ),
        "workspace",
        "cannot tell the backend a workspace opened",
        cx,
    );
}

pub struct WorkspaceStore {
    window: WindowIdentity,
    /// The repository the git module shows, or the general slot.
    active: String,
    /// In switcher order.
    open_repos: Vec<String>,
    last_repo: Option<String>,
    tabs: Entity<TabsStore>,
    mode: Entity<ModeStore>,
    release: Rc<dyn RepoRelease>,
    _restored: Subscription,
    _repos: Option<Subscription>,
}

impl WorkspaceStore {
    pub fn new(
        window: WindowIdentity,
        tabs: Entity<TabsStore>,
        mode: Entity<ModeStore>,
        release: Rc<dyn RepoRelease>,
        cx: &mut Context<Self>,
    ) -> Self {
        let last_repo =
            Persisted::read::<Option<String>>(&last_repo_key(&window.key), cx).flatten();
        let restored = cx.subscribe(&tabs, |this, tabs, event, cx| {
            if *event == TabsEvent::Hydrated && !this.window.is_files_window() {
                let mut open = Vec::new();
                for tab in tabs.read(cx).tabs() {
                    let key = tabs.read(cx).key_of(tab);
                    if is_repo_workspace(&key) && !open.contains(&key) {
                        open.push(key);
                    }
                }
                this.open_repos = open;
                this.close_listed_out(cx);
                cx.notify();
            }
        });
        let repos = Shared::<CodeRepos>::try_get(cx).map(|repos| {
            cx.subscribe(&repos, |this, _, listed: &ReposListed, cx| {
                this.close_missing(&listed.0, cx);
            })
        });
        Self {
            window,
            active: GENERAL_WORKSPACE.to_owned(),
            open_repos: Vec::new(),
            last_repo,
            tabs,
            mode,
            release,
            _restored: restored,
            _repos: repos,
        }
    }

    /// Against the last list, for workspaces restored after it came.
    fn close_listed_out(&mut self, cx: &mut Context<Self>) {
        if let Some(live) = Shared::<CodeRepos>::try_get(cx).and_then(|r| r.read(cx).listed()) {
            self.close_missing(&live, cx);
        }
    }

    fn close_missing(&mut self, live: &[String], cx: &mut Context<Self>) {
        for repo in self.open_repos.clone() {
            if !live.contains(&repo) {
                self.close_repo_workspace(&repo, cx);
            }
        }
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    pub fn open_repos(&self) -> &[String] {
        &self.open_repos
    }

    pub fn last_repo_key(&self) -> Option<&str> {
        self.last_repo.as_deref()
    }

    /// The slot whose tabs the strip shows: the active repository or the general slot in the git
    /// module, else the active module's id.
    pub fn visible_workspace(&self, cx: &App) -> String {
        if self.window.is_files_window() {
            return FILES_WORKSPACE.to_owned();
        }
        // A review window shows one repository's diff tabs, whatever the module.
        if self.window.role == WindowRole::AdeReview {
            return self.active.clone();
        }
        let mode = self.mode.read(cx).active();
        if mode == "git" {
            self.active.clone()
        } else {
            mode.to_owned()
        }
    }

    fn set_last_repo(&mut self, repo: Option<String>, cx: &App) {
        let key = last_repo_key(&self.window.key);
        match &repo {
            Some(repo) => {
                if let Err(error) = Persisted::write(&key, repo, cx) {
                    log::warn("workspace", "cannot save the last repository", Some(&error));
                }
            }
            None => Persisted::remove(&key, cx),
        }
        self.last_repo = repo;
    }

    pub fn activate_workspace(&mut self, key: &str, cx: &mut Context<Self>) {
        self.active = key.to_owned();
        if key != GENERAL_WORKSPACE {
            self.set_last_repo(Some(key.to_owned()), cx);
        }
        cx.notify();
    }

    fn add_repo(&mut self, repo_id: &str) {
        if !self.open_repos.iter().any(|id| id == repo_id) {
            self.open_repos.push(repo_id.to_owned());
        }
    }

    /// Adds the repository to the switcher, makes its graph tab, tells the backend, activates it
    /// and enters the git module.
    pub fn open_repo_workspace(&mut self, repo_id: &str, cx: &mut Context<Self>) {
        self.add_repo(repo_id);
        self.tabs
            .update(cx, |tabs, cx| tabs.ensure_workspace_shell(repo_id, cx));
        tell_opened(repo_id, cx);
        self.activate_workspace(repo_id, cx);
        self.mode.update(cx, |mode, cx| mode.set_mode("git", cx));
    }

    /// A review window shows diff tabs only: no graph tab, no module change.
    pub fn open_review_workspace(&mut self, repo_id: &str, cx: &mut Context<Self>) {
        self.add_repo(repo_id);
        tell_opened(repo_id, cx);
        self.activate_workspace(repo_id, cx);
    }

    /// Closes all the repository's tabs, drops it from the switcher and frees what it holds.
    pub fn close_repo_workspace(&mut self, repo_id: &str, cx: &mut Context<Self>) {
        self.tabs
            .update(cx, |tabs, cx| tabs.close_workspace_tabs(repo_id, cx));
        self.open_repos.retain(|id| id != repo_id);
        log::fire(
            client::call(
                bridge::CODE_WORKSPACE_SERVICE_CLOSE_WORKSPACE,
                (CodeWorkspaceIdArgs {
                    id: repo_id.to_owned(),
                },),
                cx,
            ),
            "workspace",
            "cannot tell the backend a workspace closed",
            cx,
        );
        self.release.release(repo_id, cx);
        if self.last_repo.as_deref() == Some(repo_id) {
            self.set_last_repo(None, cx);
        }
        if self.active == repo_id {
            self.activate_workspace(GENERAL_WORKSPACE, cx);
        }
        cx.notify();
    }

    /// After the saved tabs came back: every restored repository gets its shell, and a window
    /// that shows no repository falls onto the last one, else the first, so a relaunch skips
    /// the empty start screen. Not for the files window.
    pub fn settle_restored(&mut self, cx: &mut Context<Self>) {
        if self.window.is_files_window() {
            return;
        }
        for repo in self.open_repos.clone() {
            self.tabs
                .update(cx, |tabs, cx| tabs.ensure_workspace_shell(&repo, cx));
        }
        if self.active == GENERAL_WORKSPACE && !self.open_repos.is_empty() {
            let target = match &self.last_repo {
                Some(last) if self.open_repos.contains(last) => last.clone(),
                _ => self.open_repos[0].clone(),
            };
            self.activate_workspace(&target, cx);
        }
    }
}
