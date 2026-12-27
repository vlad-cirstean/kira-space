//! Opening the tabs of repository workspaces: files, diffs, terminals and the pinned graph tab.

use gpui::Context;
use kira_wire::Json;
use kira_wire::model::TabRecord;
use serde_json::json;

use super::kinds::{LOCAL_FILE, REPO_DIFF, REPO_FILE, REPO_GRAPH, REPO_MULTI_DIFF, TERMINAL};
use super::state::{
    LocalFileState, RepoDiffState, RepoFileState, RepoGraphState, RepoMultiDiffState, ReviewRef,
    TerminalState, Working, to_json,
};
use super::store::{TabsEvent, TabsStore};
use super::{OpenTab, Opened};
use crate::ids::new_op_uuid;
pub use crate::terminals::canonical_path;
use crate::workspace::GENERAL_WORKSPACE;

/// The scope of the main strip's multi-select.
pub const WORKBENCH_TAB_SCOPE: &str = "workbench";

/// Where an editor places the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reveal {
    pub line: i64,
    pub column: Option<i64>,
    pub end_column: Option<i64>,
}

impl Reveal {
    /// The start of a line, counted from 1.
    pub fn line(line: i64) -> Self {
        Self {
            line,
            column: None,
            end_column: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct OpenRepoFile {
    pub preview: bool,
    pub reveal: Option<Reveal>,
    /// Opens the file read-only at this revision; part of the tab's identity.
    pub rev: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Revisions {
    pub left: String,
    pub right: String,
    pub left_label: String,
    pub right_label: String,
}

/// A diff tab to reuse or open. It is keyed by path, revisions and review, or by path and branch
/// for an uncommitted file.
#[derive(Clone, Debug, Default)]
pub struct DiffOpen {
    pub repo_id: String,
    pub path: String,
    pub revisions: Revisions,
    pub review: Option<ReviewRef>,
    /// A permanent tab instead of a preview.
    pub pinned: bool,
    /// Bulk opens ("Open all changes") join one cohort after the first.
    pub preview_cohort: bool,
    pub working: Option<Working>,
}

/// How a terminal tab was launched.
#[derive(Clone, Debug, Default)]
pub struct TerminalLaunch {
    pub command: String,
    pub label: String,
    pub color: Option<String>,
    pub kind: Option<String>,
    pub script_id: String,
    pub launch_token: String,
    pub task_id: String,
    pub branch_id: String,
    pub prepared: String,
}

#[derive(Clone, Debug, Default)]
pub struct OpenTerminal {
    pub workspace_id: String,
    pub cwd: String,
    pub code_repo_id: String,
    pub launch: Option<TerminalLaunch>,
    /// The tab the new one replaces in place.
    pub replace: Option<String>,
}

fn diff_state(open: &DiffOpen) -> RepoDiffState {
    let (left, right) = (&open.revisions.left, &open.revisions.right);
    RepoDiffState {
        left: Some(left.clone()),
        right: Some(right.clone()),
        left_label: Some(open.revisions.left_label.clone()),
        right_label: Some(open.revisions.right_label.clone()),
        review: open.review.clone(),
        working: open.working.clone(),
    }
}

fn str_of<'a>(state: &'a Json, key: &str) -> Option<&'a str> {
    state.get(key).and_then(Json::as_str)
}

impl TabsStore {
    /// Opens a repository file. A tab of the same path at another revision is another tab.
    pub fn open_repo_file(
        &mut self,
        repo_id: &str,
        path: &str,
        opts: OpenRepoFile,
        cx: &mut Context<Self>,
    ) -> Opened {
        let rev = opts.rev.as_deref();
        let key = self.key_for(REPO_FILE, Some(repo_id));
        let existing = self
            .tabs()
            .iter()
            .find(|t| {
                t.kind == REPO_FILE
                    && t.workspace_id.as_deref() == Some(repo_id)
                    && t.path == path
                    && str_of(&t.state, "rev") == rev
            })
            .map(|t| t.id.clone());
        let opened = match existing {
            Some(id) => {
                self.activate(&id, cx);
                // A permanent open promotes the preview tab.
                if !opts.preview {
                    self.remove_from_preview_cohort(&key, &id);
                }
                Opened { id, reused: true }
            }
            None => self.open(
                OpenTab {
                    kind: REPO_FILE.into(),
                    path: path.into(),
                    state: to_json(&RepoFileState {
                        reveal_line: opts.reveal.map(|r| r.line),
                        markdown_reading: false,
                        rev: opts.rev.clone(),
                    }),
                    workspace_id: Some(repo_id.into()),
                    preview: opts.preview,
                    ..OpenTab::default()
                },
                cx,
            ),
        };
        self.reveal(&opened.id, REPO_FILE, opts.reveal, cx);
        opened
    }

    /// A file from outside every imported repository: read-only, in the general workspace, one
    /// tab per absolute path.
    pub fn open_local_file(
        &mut self,
        path: &str,
        reveal: Option<Reveal>,
        cx: &mut Context<Self>,
    ) -> Opened {
        let opened = self.open(
            OpenTab {
                kind: LOCAL_FILE.into(),
                path: path.into(),
                state: to_json(&LocalFileState {
                    reveal_line: reveal.map(|r| r.line),
                    markdown_reading: false,
                }),
                workspace_id: Some(GENERAL_WORKSPACE.into()),
                reuse: true,
                ..OpenTab::default()
            },
            cx,
        );
        self.reveal(&opened.id, LOCAL_FILE, reveal, cx);
        opened
    }

    /// The reveal a tab's view has still to apply, column included.
    pub fn take_reveal(&mut self, id: &str) -> Option<Reveal> {
        self.reveals.remove(id)
    }

    fn reveal(&mut self, id: &str, kind: &str, reveal: Option<Reveal>, cx: &mut Context<Self>) {
        let Some(reveal) = reveal else { return };
        self.patch_tab_state(id, kind, &json!({ "revealLine": reveal.line }), true, cx);
        self.reveals.insert(id.to_owned(), reveal);
        cx.emit(TabsEvent::Reveal {
            id: id.to_owned(),
            reveal,
        });
    }

    /// HEAD against the worktree, a permanent tab; a second open activates the first.
    pub fn open_repo_diff(&mut self, repo_id: &str, path: &str, cx: &mut Context<Self>) -> Opened {
        self.open(
            OpenTab {
                kind: REPO_DIFF.into(),
                path: path.into(),
                state: to_json(&RepoDiffState::default()),
                workspace_id: Some(repo_id.into()),
                reuse: true,
                ..OpenTab::default()
            },
            cx,
        )
    }

    /// Reuse skips `open`, so it replays the cohort rules: a permanent open promotes, a preview
    /// open of a preview tab makes it the cohort's only member, and a permanent tab stays one.
    pub fn open_diff(&mut self, open: DiffOpen, cx: &mut Context<Self>) -> Opened {
        let repo = open.repo_id.clone();
        let key = self.key_for(REPO_DIFF, Some(&repo));
        let existing = self
            .tabs()
            .iter()
            .find(|t| {
                if t.kind != REPO_DIFF
                    || t.workspace_id.as_deref() != Some(repo.as_str())
                    || t.path != open.path
                {
                    return false;
                }
                let state = &t.state;
                if let Some(working) = &open.working {
                    return state.pointer("/working/branchId").and_then(Json::as_str)
                        == Some(working.branch_id.as_str());
                }
                if str_of(state, "left") != Some(open.revisions.left.as_str())
                    || str_of(state, "right") != Some(open.revisions.right.as_str())
                {
                    return false;
                }
                // A single-commit branch's review diff has the same revisions as the commit tab,
                // so the review decides.
                let branch = state.pointer("/review/branch").and_then(Json::as_str);
                match &open.review {
                    None => state.get("review").is_none_or(Json::is_null),
                    Some(review) => branch == Some(review.branch.as_str()),
                }
            })
            .map(|t| t.id.clone());
        if let Some(id) = existing {
            if open.pinned {
                self.remove_from_preview_cohort(&key, &id);
            } else if !open.preview_cohort && self.is_preview(&id) {
                self.evict_preview_cohort(&key, Some(&id), cx);
            }
            self.activate(&id, cx);
            return Opened { id, reused: true };
        }
        self.open(
            OpenTab {
                kind: REPO_DIFF.into(),
                path: open.path.clone(),
                state: to_json(&diff_state(&open)),
                workspace_id: Some(repo),
                preview: !open.pinned,
                preview_cohort: open.preview_cohort,
                ..OpenTab::default()
            },
            cx,
        )
    }

    /// One commit's changed files in one tab; `right` is the unique path.
    pub fn open_multi_diff(
        &mut self,
        repo_id: &str,
        files: Vec<String>,
        revisions: Revisions,
        review: Option<ReviewRef>,
        cx: &mut Context<Self>,
    ) -> Opened {
        self.open(
            OpenTab {
                kind: REPO_MULTI_DIFF.into(),
                path: revisions.right.clone(),
                state: to_json(&RepoMultiDiffState {
                    left: revisions.left,
                    right: revisions.right,
                    left_label: revisions.left_label,
                    right_label: revisions.right_label,
                    files,
                    review,
                }),
                workspace_id: Some(repo_id.into()),
                reuse: true,
                ..OpenTab::default()
            },
            cx,
        )
    }

    /// An uncommitted file of a task branch's worktree. `left` and `right` only key the editor's
    /// models; `working_label` is the right side's label.
    pub fn open_working_review(
        &mut self,
        repo_id: &str,
        path: &str,
        branch_id: &str,
        pinned: bool,
        working_label: &str,
        cx: &mut Context<Self>,
    ) -> Opened {
        self.open_diff(
            DiffOpen {
                repo_id: repo_id.into(),
                path: path.into(),
                revisions: Revisions {
                    left: format!("working-head:{branch_id}"),
                    right: format!("working:{branch_id}"),
                    left_label: "HEAD".into(),
                    right_label: working_label.into(),
                },
                pinned,
                working: Some(Working {
                    branch_id: branch_id.into(),
                }),
                ..DiffOpen::default()
            },
            cx,
        )
    }

    /// Opens a terminal tab in `workspace_id`, never reused.
    pub fn open_terminal(&mut self, open: OpenTerminal, cx: &mut Context<Self>) -> Opened {
        let launch = open.launch.unwrap_or_default();
        let state = TerminalState {
            cwd: canonical_path(&open.cwd),
            code_repo_id: open.code_repo_id,
            command: launch.command,
            label: launch.label,
            color: launch.color.unwrap_or_else(|| "none".into()),
            launch_kind: launch.kind.unwrap_or_else(|| "shell".into()),
            script_id: launch.script_id,
            launch_token: launch.launch_token,
            task_id: launch.task_id,
            branch_id: launch.branch_id,
            prepared: launch.prepared,
        };
        self.open(
            OpenTab {
                kind: TERMINAL.into(),
                path: open.cwd,
                state: to_json(&state),
                workspace_id: Some(open.workspace_id),
                replace: open.replace,
                ..OpenTab::default()
            },
            cx,
        )
    }

    /// A pinned graph tab that never activates, so that creating a workspace shell cannot take a
    /// restored session's active tab. The workspace id is its path, which may not be empty.
    pub fn create_pinned_graph_tab(
        &mut self,
        workspace_id: &str,
        cx: &mut Context<Self>,
    ) -> TabRecord {
        let record = TabRecord {
            id: new_op_uuid(),
            connection_id: None,
            path: workspace_id.to_owned(),
            kind: REPO_GRAPH.to_owned(),
            state: to_json(&RepoGraphState::default()),
            order: i64::try_from(self.tabs().len()).unwrap_or(i64::MAX),
            active: false,
            workspace_id: Some(workspace_id.to_owned()),
        };
        self.push_tab(record.clone());
        self.save_now(cx);
        cx.notify();
        record
    }

    /// Makes sure the repository's slot has its graph tab and an active tab.
    pub fn ensure_workspace_shell(&mut self, repo_id: &str, cx: &mut Context<Self>) {
        let key = self.key_for(REPO_GRAPH, Some(repo_id));
        let has_graph = self
            .tabs_for_workspace(&key)
            .iter()
            .any(|t| t.kind == REPO_GRAPH);
        if !has_graph {
            self.create_pinned_graph_tab(repo_id, cx);
        }
        let any_active = self.tabs_for_workspace(&key).iter().any(|t| t.active);
        if !any_active
            && let Some(graph) = self
                .tabs_for_workspace(&key)
                .iter()
                .find(|t| t.kind == REPO_GRAPH)
                .map(|t| t.id.clone())
        {
            self.activate(&graph, cx);
        }
    }

    /// Closes the active tab of `key`, or the whole selection when it holds the active tab and
    /// others.
    pub fn close_active_tab(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(id) = self.active_id(key).map(str::to_owned) else {
            return;
        };
        if self.selection().is_multi(WORKBENCH_TAB_SCOPE, &id) {
            let ids = self.selection().selected(WORKBENCH_TAB_SCOPE).to_vec();
            self.close_tabs(&ids, cx).detach();
        } else {
            self.close_tab(&id, cx).detach();
        }
    }
}
