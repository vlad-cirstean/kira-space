//! The repository's worktrees and the preflights of adding and removing one.

use gpui::{Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_core::log;
use kira_wire::gitpreflight::{WorktreeAddPreflight, WorktreeRemovePreflight};
use kira_wire::gitrpc;
use kira_wire::gitsession::WorktreeEntry;

use crate::client::GitWindow;
use crate::scope::{on_repo_changed, request};
use crate::worktree::order_worktrees;

pub struct Worktrees {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    entries: Vec<WorktreeEntry>,
    loading: Option<Task<()>>,
    _changed: Subscription,
}

impl Worktrees {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, kind, cx| {
                if kind == "refsChanged" {
                    this.reload(cx);
                }
            },
        );
        Self {
            window,
            repo_id: None,
            entries: Vec::new(),
            loading: None,
            _changed: changed,
        }
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.repo_id = repo_id;
        if self.repo_id.is_some() {
            self.reload(cx);
        } else {
            self.loading = None;
            self.entries.clear();
            cx.notify();
        }
    }

    /// Current first, then main, then by path.
    pub fn entries(&self) -> &[WorktreeEntry] {
        &self.entries
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_WORKTREE_LIST,
            GitWorktreeListArgs,
            gitrpc::WorktreeListParams { repo_id },
            cx
        );
        self.loading = Some(cx.spawn(async move |this, cx| match call.await {
            Ok(mut listed) => {
                order_worktrees(&mut listed.worktrees);
                this.update(cx, |this, cx| {
                    this.entries = listed.worktrees;
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("gitWorktrees", "worktree.list failed", Some(&error)),
        }));
    }

    /// `params.repo_id` is filled in here.
    pub fn preview_add(
        &mut self,
        mut params: gitrpc::PreflightWorktreeAddParams,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<WorktreeAddPreflight, CallError>>> {
        params.repo_id = self.repo_id.clone()?;
        Some(request!(
            self.window,
            GIT_SERVICE_PREFLIGHT_WORKTREE_ADD,
            GitPreflightWorktreeAddArgs,
            params,
            cx
        ))
    }

    pub fn preview_remove(
        &mut self,
        path: String,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<WorktreeRemovePreflight, CallError>>> {
        let params = gitrpc::PreflightWorktreeRemoveParams {
            repo_id: self.repo_id.clone()?,
            path,
        };
        Some(request!(
            self.window,
            GIT_SERVICE_PREFLIGHT_WORKTREE_REMOVE,
            GitPreflightWorktreeRemoveArgs,
            params,
            cx
        ))
    }
}
