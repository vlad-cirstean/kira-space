//! The repository's worktrees and the preflights of adding and removing one.

use gpui::{Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_wire::gitpreflight::{WorktreeAddPreflight, WorktreeRemovePreflight};
use kira_wire::gitrpc;
use kira_wire::gitsession::WorktreeEntry;

use crate::client::GitWindow;
use crate::scope::{RepoListing, follows_refs, on_refs_changed, reading, request};
use crate::worktree::order_worktrees;

pub struct Worktrees {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    entries: Vec<WorktreeEntry>,
    loading: Option<Task<()>>,
    /// The last list read's answer: `None` until one arrives.
    failed: Option<Option<String>>,
    _changed: Subscription,
}

follows_refs!(Worktrees);

impl RepoListing for Worktrees {
    fn repo_slot(&mut self) -> &mut Option<String> {
        &mut self.repo_id
    }

    fn forget(&mut self) {
        self.loading = None;
        self.failed = None;
        self.entries.clear();
    }
}

impl Worktrees {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_refs_changed(cx);
        Self {
            window,
            repo_id: None,
            loading: None,
            failed: None,
            entries: Vec::new(),
            _changed: changed,
        }
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.follow_repo(repo_id, cx);
    }

    /// Current first, then main, then by path.
    pub fn entries(&self) -> &[WorktreeEntry] {
        &self.entries
    }

    pub fn is_loading(&self) -> bool {
        self.failed.is_none()
    }

    pub fn error(&self) -> Option<&str> {
        self.failed.as_ref()?.as_deref()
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
        self.loading = Some(reading(call, cx, |this: &mut Self, read, _| match read {
            Ok(mut listed) => {
                order_worktrees(&mut listed.worktrees);
                this.entries = listed.worktrees;
                this.failed = Some(None);
            }
            Err(error) => this.failed = Some(Some(error)),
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
