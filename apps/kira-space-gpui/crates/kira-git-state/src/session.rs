//! One repository's git state in one window: the hold on it and the stores that follow it. Kept
//! until the repository's workspace closes, whether or not a view shows it.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, AppContext as _, BorrowAppContext as _, Context, Entity, Global, Task};
use kira_backend::CallError;
use kira_core::per_window;
use kira_core::tabs::store::TabsStore;
use kira_core::workspace::RepoRelease;
use kira_wire::gitrpc::RepoOpenResult;

use crate::change_requests::ChangeRequests;
use crate::client::{self, GitWindow, RepoHold};
use crate::commit_detail::Detail;
use crate::graph_view::GraphView;
use crate::host::Host;
use crate::ops::Ops;
use crate::refs::Refs;
use crate::repo_settings::RepoSettings;
use crate::search_state::Search;
use crate::stash::Stashes;
use crate::working::Working;
use crate::worktrees::Worktrees;

/// Where opening the repository stands.
pub enum Opening {
    Running,
    /// Answered: a repository, or why the path is none.
    Answered(Rc<RepoOpenResult>),
    Failed(CallError),
}

pub struct GitSession {
    window: Entity<GitWindow>,
    path: String,
    hold: Option<RepoHold>,
    opening: Opening,
    pub graph: Entity<GraphView>,
    pub refs: Entity<Refs>,
    pub settings: Entity<RepoSettings>,
    pub ops: Entity<Ops>,
    pub working: Entity<Working>,
    pub stashes: Entity<Stashes>,
    pub worktrees: Entity<Worktrees>,
    pub detail: Entity<Detail>,
    pub change_requests: Entity<ChangeRequests>,
    pub search: Entity<Search>,
    reading: Option<Task<()>>,
    /// A commit asked to be shown, until a view takes it.
    reveal: Option<String>,
}

impl GitSession {
    pub fn new(window_key: &str, path: &str, cx: &mut Context<Self>) -> Self {
        let window = GitWindow::of(window_key, cx);
        let refs = cx.new(|cx| Refs::new(window.clone(), cx));
        let settings = cx.new(|cx| RepoSettings::new(window.clone(), cx));
        let ops = cx.new(|cx| Ops::new(window.clone(), refs.clone(), settings.clone(), cx));
        let graph = cx.new(|cx| GraphView::new(window.clone(), cx));
        let change_requests = cx.new(|cx| ChangeRequests::new(window.clone(), cx));
        let search = cx.new(|cx| {
            Search::new(
                window.clone(),
                refs.clone(),
                graph.clone(),
                change_requests.clone(),
                cx,
            )
        });
        let mut session = Self {
            graph,
            search,
            working: cx.new(|cx| Working::new(window.clone(), cx)),
            stashes: cx.new(|cx| Stashes::new(window.clone(), cx)),
            worktrees: cx.new(|cx| Worktrees::new(window.clone(), cx)),
            detail: cx.new(|_| Detail::new(window.clone())),
            change_requests,
            refs,
            settings,
            ops,
            window,
            path: path.to_owned(),
            hold: None,
            opening: Opening::Running,
            reading: None,
            reveal: None,
        };
        session.open(cx);
        session
    }

    /// Asks the view to show a commit; it stays until a view takes it, so a later one sees it.
    pub fn request_reveal(&mut self, sha: &str, cx: &mut Context<Self>) {
        self.reveal = Some(sha.to_owned());
        cx.notify();
    }

    pub fn take_reveal(&mut self) -> Option<String> {
        self.reveal.take()
    }

    pub fn window(&self) -> &Entity<GitWindow> {
        &self.window
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn opening(&self) -> &Opening {
        &self.opening
    }

    /// What the editor and diff tabs of this session's repo are opened through.
    pub fn host(&self, tabs: Entity<TabsStore>, code_repo_id: &str, repo_id: &str) -> Host {
        Host::new(self.window.clone(), tabs, code_repo_id, repo_id)
    }

    /// The backend's id, once open.
    pub fn repo_id(&self) -> Option<&str> {
        match &self.opening {
            Opening::Answered(opened) => client::repo_id(opened),
            _ => None,
        }
    }

    /// Shows another worktree of the repository in place of this one.
    pub fn switch_to(&mut self, path: &str, cx: &mut Context<Self>) {
        self.path = path.to_owned();
        self.open(cx);
    }

    /// Opens again, after a failure or a path that was no repository.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.hold = None;
        self.opening = Opening::Running;
        self.follow(None, cx);
        let path = self.path.clone();
        let hold = self.window.update(cx, |window, cx| window.hold(&path, cx));
        let opened = hold.opened();
        self.hold = Some(hold);
        self.reading = Some(cx.spawn(async move |this, cx| {
            let Some(opened) = opened.await else {
                return;
            };
            this.update(cx, |this, cx| {
                match opened {
                    Ok(opened) => {
                        let repo_id = client::repo_id(&opened).map(str::to_owned);
                        this.opening = Opening::Answered(opened);
                        this.follow(repo_id, cx);
                    }
                    Err(error) => this.opening = Opening::Failed(error),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Points every store at `repo_id`.
    fn follow(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.refs
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.settings
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.ops
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.working
            .update(cx, |s, _| s.set_repo_id(repo_id.clone()));
        self.stashes
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.worktrees
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.detail
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.change_requests
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.search
            .update(cx, |s, cx| s.set_repo_id(repo_id.clone(), cx));
        self.graph.update(cx, |s, cx| match &repo_id {
            Some(repo_id) => s.open(repo_id, cx),
            None => s.reset(cx),
        });
    }
}

/// The sessions by window and code repository.
#[derive(Default)]
pub struct GitSessions(HashMap<(String, String), Entity<GitSession>>);

impl Global for GitSessions {}

impl GitSessions {
    /// The window's session of `code_repo_id`, opened at `path` on first use. A view keeps the
    /// returned handle: closing the workspace forgets it here only.
    pub fn of(
        window_key: &str,
        code_repo_id: &str,
        path: &str,
        cx: &mut App,
    ) -> Entity<GitSession> {
        let key = (window_key.to_owned(), code_repo_id.to_owned());
        if let Some(session) = cx.try_global::<Self>().and_then(|all| all.0.get(&key)) {
            return session.clone();
        }
        let session = cx.new(|cx| GitSession::new(window_key, path, cx));
        if !cx.has_global::<Self>() {
            per_window::on_forget(forget_window, cx);
        }
        cx.default_global::<Self>();
        cx.update_global(|all: &mut Self, _| all.0.insert(key, session.clone()));
        session
    }
}

/// Drops a closed window's sessions.
fn forget_window(window_key: &str, cx: &mut App) {
    if cx.has_global::<GitSessions>() {
        cx.update_global(|all: &mut GitSessions, _| {
            all.0.retain(|(window, _), _| window != window_key);
        });
    }
}

/// Drops a closed workspace's sessions, which releases their holds.
pub struct SessionRelease;

impl RepoRelease for SessionRelease {
    fn release(&self, repo_id: &str, cx: &mut App) {
        if cx.has_global::<GitSessions>() {
            cx.update_global(|all: &mut GitSessions, _| {
                all.0.retain(|(_, code_repo), _| code_repo != repo_id);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::TestAppContext;
    use kira_backend::Backend;
    use kira_backend::fake::Fake;
    use kira_query::hub;
    use kira_wire::{Empty, bridge, gitclient, gitrpc};

    use super::*;

    #[gpui::test]
    async fn closing_the_workspace_closes_the_repository(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let backend: Arc<dyn Backend> = fake.clone();
        fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
        fake.on(bridge::GIT_SERVICE_REPO_OPEN, |_| {
            Ok(gitrpc::RepoOpenResult {
                kind: "ok".into(),
                repo: Some(gitclient::RepoSummary {
                    repo_id: "/r".into(),
                    ..Default::default()
                }),
                ..Default::default()
            })
        });
        fake.on(bridge::GIT_SERVICE_REPO_CLOSE, |_| Ok(Empty::default()));
        cx.update(|cx| {
            kira_core::clock::Clock::install_system(cx);
            kira_query::client::install(backend.clone(), cx);
            hub::install(backend.events(), cx);
        });
        let calls = |method: &str| fake.calls().iter().filter(|c| c.method == method).count();

        let (session, same) = cx.update(|cx| {
            (
                GitSessions::of("w1", "code-1", "/r", cx),
                GitSessions::of("w1", "code-1", "/r", cx),
            )
        });
        assert_eq!(session, same);
        cx.run_until_parked();
        assert_eq!(calls("GitService.RepoOpen"), 1);
        assert_eq!(
            session.read_with(cx, |s, _| s.repo_id().map(str::to_owned)),
            Some("/r".into())
        );

        drop((session, same));
        cx.update(|cx| SessionRelease.release("code-1", cx));
        cx.run_until_parked();
        assert_eq!(calls("GitService.RepoClose"), 1);
    }
}
