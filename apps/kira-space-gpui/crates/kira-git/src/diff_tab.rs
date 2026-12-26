//! The `repo-diff` and `repo-multi-diff` tabs: which reads a diff makes and where "Go to file"
//! leads.

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::tabs::kinds::REPO_MULTI_DIFF;
use kira_core::tabs::repo::{OpenRepoFile, Reveal};
use kira_core::tabs::state::{RepoDiffState, RepoMultiDiffState};
use kira_core::tabs::store::TabsStore;
use kira_git_state::client::GitWindow;
use kira_git_state::host::Host;
use kira_review::blame::{BlameSource, GitBlame, TaskBlame};
use kira_review::diff_io::{DiffIo, HeadDiffIo, RevisionDiffIo, WorkingDiffIo};
use kira_review::diff_view::{DiffPane, DiffSpec, GoToFile, LayerSpec, ReviewSite};
use kira_review::multi_diff::{MultiDiff, OpenPane};
use kira_review::review::{CommittedSource, WorkingSource, window_review};
use kira_wire::model::TabRecord;

use crate::file_tab::came_to_front;

/// What every diff of one tab shares.
#[derive(Clone)]
struct Repo {
    window_key: String,
    repo_id: String,
    tabs: gpui::Entity<TabsStore>,
}

/// The git layer's view of an imported repository.
#[derive(Clone)]
struct Held {
    git: gpui::Entity<GitWindow>,
    hold: Rc<kira_git_state::client::RepoHold>,
    git_repo_id: String,
}

impl Repo {
    fn held(&self, cx: &mut App) -> Option<Held> {
        let record = Shared::<CodeRepos>::try_get(cx)?
            .read(cx)
            .record(&self.repo_id)?
            .clone();
        if record.repo_id.is_empty() {
            return None;
        }
        let git = GitWindow::of(&self.window_key, cx);
        let hold = Rc::new(git.update(cx, |git, cx| git.hold(&record.root, cx)));
        Some(Held {
            git,
            hold,
            git_repo_id: record.repo_id,
        })
    }

    /// Opens the file in the worktree.
    fn open_worktree(&self, path: &str) -> GoToFile {
        let (tabs, repo_id, path) = (self.tabs.clone(), self.repo_id.clone(), path.to_owned());
        Rc::new(move |cx| {
            tabs.update(cx, |tabs, cx| {
                let opts = OpenRepoFile {
                    reveal: Some(Reveal {
                        line: 1,
                        column: None,
                        end_column: None,
                    }),
                    ..OpenRepoFile::default()
                };
                tabs.open_repo_file(&repo_id, &path, opts, cx);
            });
        })
    }

    /// The review layer of an uncommitted file, in the window of its branch.
    fn working_layer(&self, state: &RepoDiffState, path: &str, cx: &mut App) -> Option<LayerSpec> {
        let working = state.working.as_ref()?;
        let branch = window_review(&self.window_key, cx)
            .filter(|w| w.branch_id == working.branch_id)?
            .branch;
        let held = self.held(cx)?;
        let source = WorkingSource {
            git: held.git,
            hold: held.hold,
            repo_id: held.git_repo_id,
            branch_id: working.branch_id.clone(),
            branch,
            path: path.to_owned(),
            hash: Default::default(),
        };
        Some(LayerSpec {
            source: Rc::new(source),
            requests: None,
        })
    }

    /// The review layer of a diff between two commits of a review.
    fn committed_layer(
        &self,
        state: &RepoDiffState,
        path: &str,
        cx: &mut App,
    ) -> Option<LayerSpec> {
        let review = state.review.as_ref()?;
        if state.working.is_some() || state.left.is_none() {
            return None;
        }
        let held = self.held(cx)?;
        // Only the window of this branch can post to its change request.
        let requests = window_review(&self.window_key, cx)
            .filter(|w| w.branch == review.branch && w.code_repo_id == self.repo_id)
            .map(|w| w.requests);
        let source = CommittedSource {
            git: held.git,
            hold: held.hold,
            repo_id: held.git_repo_id,
            branch: review.branch.clone(),
            tip: review.branch_tip.clone(),
            left: state.left.clone().unwrap_or_default(),
            path: path.to_owned(),
        };
        Some(LayerSpec {
            source: Rc::new(source),
            requests,
        })
    }

    /// Blame of `path` at `rev`, the worktree's when `rev` is empty.
    fn blame(held: &Held, rev: &str, path: &str) -> Rc<dyn BlameSource> {
        Rc::new(GitBlame {
            git: held.git.clone(),
            hold: held.hold.clone(),
            repo_id: held.git_repo_id.clone(),
            rev: rev.to_owned(),
            path: path.to_owned(),
        })
    }

    fn revisions(
        &self,
        held: &Held,
        left: &str,
        right: &str,
        path: &str,
        review_branch: Option<String>,
    ) -> (Rc<dyn DiffIo>, GoToFile) {
        let Held {
            git,
            hold,
            git_repo_id,
        } = held.clone();
        let host = Host::new(git.clone(), self.tabs.clone(), &self.repo_id, &git_repo_id);
        let go: GoToFile = {
            let (rev, path) = (right.to_owned(), path.to_owned());
            Rc::new(move |cx| {
                let task = host.go_to_file(&rev, &path, 1, cx);
                cx.spawn(async move |_| {
                    if let Err(error) = task.await {
                        kira_core::log::warn("git", "go to file failed", Some(&error));
                    }
                })
                .detach();
            })
        };
        let io = Rc::new(RevisionDiffIo {
            git,
            hold,
            repo_id: git_repo_id,
            left: left.to_owned(),
            right: right.to_owned(),
            path: path.to_owned(),
            review_branch,
        });
        (io, go)
    }
}

/// `None` for a diff tab whose repository is gone.
pub(crate) fn view(
    tab: &TabRecord,
    window_key: &str,
    tabs: gpui::Entity<TabsStore>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    let repo = Repo {
        window_key: window_key.to_owned(),
        repo_id: tab.workspace_id.clone()?,
        tabs,
    };
    if tab.kind == REPO_MULTI_DIFF {
        let state: RepoMultiDiffState = serde_json::from_value(tab.state.clone()).ok()?;
        return multi(repo, state, window, cx);
    }
    let state: RepoDiffState = serde_json::from_value(tab.state.clone()).unwrap_or_default();
    let path = tab.path.clone();
    let uncommitted = state.working.is_some();
    let review = state.review.is_some().then(|| ReviewSite {
        window_key: repo.window_key.clone(),
        repo_id: repo.repo_id.clone(),
    });
    type Blamed = Option<Rc<dyn BlameSource>>;
    let (io, go, blame): (Rc<dyn DiffIo>, Option<GoToFile>, Blamed) =
        match (&state.working, &state.left) {
            (Some(working), _) => (
                Rc::new(WorkingDiffIo {
                    branch_id: working.branch_id.clone(),
                    path: path.clone(),
                }),
                None,
                Some(Rc::new(TaskBlame {
                    branch_id: working.branch_id.clone(),
                    path: path.clone(),
                })),
            ),
            (None, None) => (
                Rc::new(HeadDiffIo {
                    repo_id: repo.repo_id.clone(),
                    path: path.clone(),
                }),
                Some(repo.open_worktree(&path)),
                repo.held(cx).map(|held| Repo::blame(&held, "", &path)),
            ),
            (None, Some(left)) => {
                let right = state.right.as_deref()?;
                let branch = state.review.as_ref().map(|review| review.branch.clone());
                let held = repo.held(cx)?;
                let (io, go) = repo.revisions(&held, left, right, &path, branch);
                (io, Some(go), Some(Repo::blame(&held, right, &path)))
            }
        };
    let layer = repo
        .committed_layer(&state, &path, cx)
        .or_else(|| repo.working_layer(&state, &path, cx));
    let spec = DiffSpec {
        path,
        prefix: "repo-diff",
        uncommitted,
        blame,
        review,
        layer,
    };
    // A side read from disk may have moved while another tab was shown.
    let disk = state.left.is_none();
    let (tabs, id) = (repo.tabs.clone(), tab.id.clone());
    let pane = cx.new(|cx| {
        let mut pane = DiffPane::new(spec, io, go, window, cx);
        if disk {
            let mut shown = true;
            let returned = move |tabs: &TabsStore| came_to_front(tabs, &id, &mut shown);
            pane.reread_when(&tabs, returned, window, cx);
        }
        pane
    });
    Some(pane.into())
}

fn multi(
    repo: Repo,
    state: RepoMultiDiffState,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    let held = repo.held(cx)?;
    let branch = state.review.as_ref().map(|review| review.branch.clone());
    let (left, right) = (state.left, state.right);
    let open: OpenPane = Rc::new(move |path, window, cx| {
        let (io, go) = repo.revisions(&held, &left, &right, path, branch.clone());
        let spec = DiffSpec {
            path: path.to_owned(),
            prefix: "repo-multi-diff",
            uncommitted: false,
            blame: Some(Repo::blame(&held, &right, path)),
            review: None,
            layer: None,
        };
        cx.new(|cx| DiffPane::new(spec, io, Some(go), window, cx))
    });
    let view = cx.new(|cx| MultiDiff::new(state.files, open, window, cx));
    Some(view.into())
}
