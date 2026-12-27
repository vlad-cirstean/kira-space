//! What the graph asks of the app around it: editor tabs, links and the kept review session.

use kira_core::text::short_sha;
use kira_query::error::error_text;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Entity, EntityId, Global, Task};
use kira_backend::Call;
use kira_core::external;
use kira_core::tabs::kinds::REPO_GRAPH;
use kira_core::tabs::repo::{DiffOpen, OpenRepoFile, Reveal, Revisions};
use kira_core::tabs::state::ReviewRef;
use kira_core::tabs::store::TabsStore;
use kira_query::client;
use kira_wire::bridge::{self, OpenChangeRequestUrlArgs};
use kira_wire::gitsession::GoToTarget;
use kira_wire::porcelain::CommitDetail;
use kira_wire::{Json, gitrpc};
use serde_json::json;

use crate::client::GitWindow;
use crate::detail::find_change;
use crate::diff::{DiffSide, map_line_across_diff};
use crate::review_files::OpenRangeDiff;
use crate::scope::request;
use crate::session::GitSession;

/// git's empty tree: the left side of a file a root commit added.
const EMPTY_TREE_SHA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// One file of one commit to show as a diff tab.
#[derive(Clone, Debug, Default)]
pub struct CommitFile {
    pub sha: String,
    pub path: String,
    pub parent_index: Option<i64>,
    /// A permanent tab instead of a preview.
    pub pinned: bool,
    /// Tried when `sha` does not change the path: a stash's untracked files.
    pub fallback_sha: Option<String>,
}

/// Opens a change request's page. The backend composes the URL; a missing one does nothing.
pub(crate) fn open_page(
    window: &Entity<GitWindow>,
    repo_id: &str,
    number: i64,
    cx: &mut App,
) -> Task<Result<(), String>> {
    let params = gitrpc::ChangeRequestBrowserUrlParams {
        repo_id: repo_id.to_owned(),
        number,
    };
    let found = request!(
        window,
        GIT_SERVICE_CHANGE_REQUEST_BROWSER_URL,
        GitChangeRequestBrowserUrlArgs,
        params,
        cx
    );
    cx.spawn(async move |cx| {
        let Some(url) = found.await.map_err(|error| error_text(&error))?.url else {
            return Ok(());
        };
        cx.update(|cx| {
            client::call(
                bridge::GIT_HOST_SERVICE_OPEN_CHANGE_REQUEST_URL,
                (OpenChangeRequestUrlArgs { url },),
                cx,
            )
        })
        .await
        .map_err(|error| error_text(&error))
    })
}

/// Where "go to file" landed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoneTo {
    Live { line: i64 },
    Historical { path: String, rev: String },
    Unavailable { reason: String },
}

fn revisions(base: Option<&str>, sha: &str) -> Revisions {
    Revisions {
        left: base.unwrap_or(EMPTY_TREE_SHA).to_owned(),
        right: sha.to_owned(),
        left_label: base.map_or("empty tree", short_sha).to_owned(),
        right_label: short_sha(sha).to_owned(),
    }
}

type Resolve = Box<dyn Fn(&str, &str, &App) -> Call<GoToTarget>>;
type OpenLive = Box<dyn Fn(&str, i64, &App) -> Call<bool>>;

/// Where "go to file" resolves and opens a repository's files when the surface showing them owns
/// that: a review window resolves in its branch's worktree and opens the Files window.
pub struct GoToRoute {
    pub git_repo_id: String,
    pub resolve: Resolve,
    pub open_live: OpenLive,
}

/// By the tab store the surface opens into, so two windows keep their own.
#[derive(Default)]
struct GoToRoutes(HashMap<EntityId, Rc<GoToRoute>>);

impl Global for GoToRoutes {}

/// Sets or, with `None`, clears the route of the surface whose tabs are `tabs`.
pub fn route_go_to_file(tabs: EntityId, route: Option<GoToRoute>, cx: &mut App) {
    let routes = &mut cx.default_global::<GoToRoutes>().0;
    match route {
        Some(route) => routes.insert(tabs, Rc::new(route)),
        None => routes.remove(&tabs),
    };
}

/// One repository's side of the app: its git calls and its workspace's tabs.
#[derive(Clone)]
pub struct Host {
    window: Entity<GitWindow>,
    tabs: Entity<TabsStore>,
    /// The workspace, never the backend's repository id.
    code_repo_id: String,
    repo_id: String,
}

impl Host {
    pub fn new(
        window: Entity<GitWindow>,
        tabs: Entity<TabsStore>,
        code_repo_id: &str,
        repo_id: &str,
    ) -> Self {
        Self {
            window,
            tabs,
            code_repo_id: code_repo_id.to_owned(),
            repo_id: repo_id.to_owned(),
        }
    }

    fn detail(
        &self,
        sha: &str,
        parent_index: Option<i64>,
        cx: &mut App,
    ) -> Task<Result<CommitDetail, kira_backend::CallError>> {
        let params = gitrpc::CommitDetailParams {
            repo_id: self.repo_id.clone(),
            sha: sha.to_owned(),
            parent_index,
        };
        request!(
            self.window,
            GIT_SERVICE_COMMIT_DETAIL,
            GitCommitDetailArgs,
            params,
            cx
        )
    }

    /// Opens one changed file of a commit as a diff tab.
    pub fn open_in_editor(&self, file: CommitFile, cx: &mut App) -> Task<Result<(), String>> {
        let host = self.clone();
        cx.spawn(async move |cx| {
            let mut sha = file.sha.clone();
            let mut detail = cx
                .update(|cx| host.detail(&sha, file.parent_index, cx))
                .await
                .map_err(|error| error_text(&error))?;
            if find_change(&detail, &file.path).is_none()
                && let Some(fallback) = &file.fallback_sha
            {
                sha.clone_from(fallback);
                detail = cx
                    .update(|cx| host.detail(&sha, file.parent_index, cx))
                    .await
                    .map_err(|error| error_text(&error))?;
            }
            let Some((_, base)) = find_change(&detail, &file.path) else {
                return Err(format!(
                    "{} is not one of commit {}'s changed files",
                    file.path, file.sha
                ));
            };
            let open = DiffOpen {
                repo_id: host.code_repo_id.clone(),
                path: file.path.clone(),
                revisions: revisions(base, &sha),
                pinned: file.pinned,
                ..DiffOpen::default()
            };
            cx.update(|cx| {
                host.tabs.update(cx, |tabs, cx| tabs.open_diff(open, cx));
            });
            Ok(())
        })
    }

    /// Opens a commit's changed files as one tab; answers how many there are.
    pub fn open_all_changes(
        &self,
        sha: &str,
        parent_index: Option<i64>,
        cx: &mut App,
    ) -> Task<Result<usize, String>> {
        let detail = self.detail(sha, parent_index, cx);
        let (host, sha) = (self.clone(), sha.to_owned());
        cx.spawn(async move |cx| {
            let detail = detail.await.map_err(|error| error_text(&error))?;
            let base = usize::try_from(detail.parent_index)
                .ok()
                .and_then(|i| detail.parents.get(i));
            let revisions = revisions(base.map(String::as_str), &sha);
            let files: Vec<String> = detail.files.iter().map(|f| f.path.clone()).collect();
            let count = files.len();
            cx.update(|cx| {
                host.tabs.update(cx, |tabs, cx| {
                    tabs.open_multi_diff(&host.code_repo_id, files, revisions, None, cx)
                });
            });
            Ok(count)
        })
    }

    /// An uncommitted file against HEAD.
    pub fn open_working_diff(&self, path: &str, cx: &mut App) {
        self.tabs.update(cx, |tabs, cx| {
            tabs.open_repo_diff(&self.code_repo_id, path, cx)
        });
    }

    /// The review's diff of one file, from the review's left revision to the branch tip.
    pub fn open_range_diff(&self, open: &OpenRangeDiff, cx: &mut App) {
        let diff = DiffOpen {
            repo_id: self.code_repo_id.clone(),
            path: open.path.clone(),
            revisions: Revisions {
                left: open.left_rev.clone(),
                right: open.branch_tip.clone(),
                left_label: open.left_label.clone(),
                right_label: open.branch.clone(),
            },
            review: Some(ReviewRef {
                branch: open.branch.clone(),
                branch_tip: open.branch_tip.clone(),
                left_label: open.left_label.clone(),
            }),
            pinned: open.pinned,
            ..DiffOpen::default()
        };
        self.tabs.update(cx, |tabs, cx| tabs.open_diff(diff, cx));
    }

    /// Shows a file as it was at `rev`, or the live file where it still is that one.
    pub fn go_to_file(
        &self,
        rev: &str,
        path: &str,
        line: i64,
        cx: &mut App,
    ) -> Task<Result<GoneTo, String>> {
        let route = cx
            .try_global::<GoToRoutes>()
            .and_then(|all| all.0.get(&self.tabs.entity_id()))
            .filter(|route| route.git_repo_id == self.repo_id)
            .cloned();
        let target = match &route {
            Some(route) => {
                let call = (route.resolve)(rev, path, cx);
                cx.background_executor().spawn(call.wait())
            }
            None => {
                let params = gitrpc::FileGoToTargetParams {
                    repo_id: self.repo_id.clone(),
                    rev: rev.to_owned(),
                    path: path.to_owned(),
                };
                request!(
                    self.window,
                    GIT_SERVICE_FILE_GO_TO_TARGET,
                    GitFileGoToTargetArgs,
                    params,
                    cx
                )
            }
        };
        let (host, path) = (self.clone(), path.to_owned());
        cx.spawn(async move |cx| {
            let target = target.await.map_err(|error| error_text(&error))?;
            let open = |path: &str, line: i64, rev: Option<String>, cx: &mut App| {
                let opts = OpenRepoFile {
                    preview: true,
                    reveal: Some(Reveal {
                        line,
                        column: None,
                        end_column: None,
                    }),
                    rev,
                };
                host.tabs.update(cx, |tabs, cx| {
                    tabs.open_repo_file(&host.code_repo_id, path, opts, cx)
                });
            };
            Ok(match target.kind.as_str() {
                "live" => {
                    let line = map_line_across_diff(&target.hunks, line, DiffSide::Old);
                    match route {
                        Some(route) => {
                            let call = cx.update(|cx| (route.open_live)(&path, line, cx));
                            call.await.map_err(|error| error_text(&error))?;
                        }
                        None => cx.update(|cx| open(&path, line, None, cx)),
                    }
                    GoneTo::Live { line }
                }
                "historical" => {
                    cx.update(|cx| open(&target.path, line, Some(target.rev.clone()), cx));
                    GoneTo::Historical {
                        path: target.path,
                        rev: target.rev,
                    }
                }
                _ => GoneTo::Unavailable {
                    reason: target.reason,
                },
            })
        })
    }

    pub fn open_change_request(&self, number: i64, cx: &mut App) -> Task<Result<(), String>> {
        open_page(&self.window, &self.repo_id, number, cx)
    }

    /// A link out of a commit message: untrusted text, so only web links leave.
    pub fn open_external_link(&self, url: &str, cx: &mut App) {
        external::open_url(url, cx);
    }

    fn graph_tab(&self, cx: &App) -> Option<String> {
        let tabs = self.tabs.read(cx);
        let key = tabs.key_for(REPO_GRAPH, Some(&self.code_repo_id));
        tabs.tabs_for_workspace(&key)
            .iter()
            .find(|t| t.kind == REPO_GRAPH)
            .map(|t| t.id.clone())
    }

    /// Shows the graph tab on a commit; `false` where the repository has no graph tab.
    pub fn reveal_in_graph(&self, session: &Entity<GitSession>, sha: &str, cx: &mut App) -> bool {
        let Some(tab) = self.graph_tab(cx) else {
            return false;
        };
        self.tabs.update(cx, |tabs, cx| tabs.activate(&tab, cx));
        session.update(cx, |session, cx| session.request_reveal(sha, cx));
        true
    }

    /// The review's resume point is kept with the graph tab; `None` clears it.
    pub fn save_review_session(&self, review: Option<Json>, cx: &mut App) {
        let Some(tab) = self.graph_tab(cx) else {
            return;
        };
        let patch = json!({ "reviewSession": review });
        self.tabs.update(cx, |tabs, cx| {
            tabs.patch_tab_state(&tab, REPO_GRAPH, &patch, false, cx);
        });
    }

    pub fn load_review_session(&self, cx: &App) -> Option<Json> {
        let tab = self.graph_tab(cx)?;
        let state = &self.tabs.read(cx).tab(&tab)?.state;
        state.get("reviewSession").filter(|s| !s.is_null()).cloned()
    }
}
