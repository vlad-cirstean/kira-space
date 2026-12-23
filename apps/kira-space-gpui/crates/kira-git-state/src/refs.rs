//! The branches, tags and head of the shown repository.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{Context, Entity, Subscription, Task};
use kira_core::log;
use kira_wire::gitclient::HeadState;
use kira_wire::porcelain::RefRow;
use kira_wire::{gitrpc, gitsession};

use crate::client::GitWindow;
use crate::scope::{on_repo_changed, request};

pub struct Refs {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    listed: Rc<gitsession::RefsResult>,
    head: Option<HeadState>,
    loading: Option<Task<()>>,
    _changed: Subscription,
}

impl Refs {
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
            listed: Rc::default(),
            head: None,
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
            self.listed = Rc::default();
            self.head = None;
            cx.notify();
        }
    }

    pub fn listed(&self) -> &Rc<gitsession::RefsResult> {
        &self.listed
    }

    pub fn head(&self) -> Option<&HeadState> {
        self.head.as_ref()
    }

    pub fn current_branch_name(&self) -> Option<&str> {
        self.head
            .as_ref()
            .filter(|head| head.kind == "branch")
            .map(|head| head.name.as_str())
    }

    pub fn branch(&self, short_name: &str) -> Option<&RefRow> {
        self.listed
            .branches
            .iter()
            .find(|row| row.short_name == short_name)
    }

    /// Every ref by the commit it marks; an annotated tag marks the commit it points at.
    pub fn badges_by_sha(&self) -> HashMap<&str, Vec<&RefRow>> {
        let mut badges: HashMap<&str, Vec<&RefRow>> = HashMap::new();
        let listed = &self.listed;
        for row in listed.branches.iter().chain(&listed.remote_branches) {
            badges.entry(&row.object_id).or_default().push(row);
        }
        for row in &listed.tags {
            let sha = row.peeled_object_id.as_ref().unwrap_or(&row.object_id);
            badges.entry(sha).or_default().push(row);
        }
        badges
    }

    pub fn worktree_branches(&self) -> HashSet<&str> {
        self.listed
            .branches
            .iter()
            .filter(|row| row.checked_out_in.is_some())
            .map(|row| row.short_name.as_str())
            .collect()
    }

    pub fn apply_head(&mut self, head: HeadState, cx: &mut Context<Self>) {
        self.head = Some(head);
        cx.notify();
    }

    /// Reads the refs again; a later read replaces one still in flight.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REFS_LIST,
            GitRefsListArgs,
            gitrpc::RefsListParams { repo_id },
            cx
        );
        self.loading = Some(cx.spawn(async move |this, cx| match call.await {
            Ok(listed) => {
                this.update(cx, |this, cx| {
                    this.head = Some(listed.head.clone());
                    this.listed = Rc::new(listed);
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("gitRefs", "refs.list failed", Some(&error)),
        }));
    }
}

#[cfg(test)]
#[path = "refs_tests.rs"]
mod tests;
