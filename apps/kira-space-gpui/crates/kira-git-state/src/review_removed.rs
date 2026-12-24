//! Reviewed lines that left the branch, committed and uncommitted, each kept until dismissed.

use std::time::Duration;

use gpui::{Context, Entity, Subscription, Task};
use kira_core::timer::Debounce;
use kira_wire::gitrpc;
use kira_wire::gitsession::ReviewRemovedEntry;

use crate::client::{GitWindow, RepoHold};
use crate::review_repaint::{Repaint, ReviewRepaint};
use crate::scope::{RefsFollower, on_refs_changed, request};

/// Wait after a change that may have moved the lines, so a burst reads once.
const SETTLE: Duration = Duration::from_millis(300);

#[derive(Clone, Debug)]
pub struct Target {
    /// The repository's root, held so the backend knows `repo_id`.
    pub root: String,
    pub repo_id: String,
    pub branch: String,
    pub base: String,
}

pub struct ReviewRemoved {
    window: Entity<GitWindow>,
    target: Target,
    hold: RepoHold,
    entries: Vec<ReviewRemovedEntry>,
    dismissing: Vec<String>,
    dismiss_failed: bool,
    settle: Debounce<Self>,
    loading: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl RefsFollower for ReviewRemoved {
    fn followed_repo(&self) -> Option<&str> {
        Some(&self.target.repo_id)
    }

    fn refs_moved(&mut self, cx: &mut Context<Self>) {
        self.reload_soon(cx);
    }
}

impl ReviewRemoved {
    pub fn new(window: Entity<GitWindow>, target: Target, cx: &mut Context<Self>) -> Self {
        let hold = window.update(cx, |window, cx| window.hold(&target.root, cx));
        let bus = ReviewRepaint::bus(cx);
        let subscriptions = [
            on_refs_changed(cx),
            cx.subscribe(&bus, |this: &mut Self, _, repaint: &Repaint, cx| {
                if let Repaint::Mark {
                    repo_id, branch, ..
                } = repaint
                    && *repo_id == this.target.repo_id
                    && *branch == this.target.branch
                {
                    this.reload_soon(cx);
                }
            }),
        ];
        let mut removed = Self {
            window,
            target,
            hold,
            entries: Vec::new(),
            dismissing: Vec::new(),
            dismiss_failed: false,
            settle: Debounce::new(SETTLE),
            loading: None,
            _subscriptions: subscriptions,
        };
        removed.reload(cx);
        removed
    }

    pub fn entries(&self) -> &[ReviewRemovedEntry] {
        &self.entries
    }

    pub fn dismissing(&self, id: &str) -> bool {
        self.dismissing.iter().any(|d| d == id)
    }

    pub fn dismiss_failed(&self) -> bool {
        self.dismiss_failed
    }

    pub fn reload_soon(&mut self, cx: &mut Context<Self>) {
        self.settle.call(cx, |this, cx| this.reload(cx));
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let opened = self.hold.opened();
        let window = self.window.clone();
        let params = gitrpc::ReviewRemovedListParams {
            repo_id: self.target.repo_id.clone(),
            branch: self.target.branch.clone(),
            base: self.target.base.clone(),
        };
        self.loading = Some(cx.spawn(async move |this, cx| {
            opened.await;
            let call = request!(
                window,
                GIT_SERVICE_REVIEW_REMOVED_LIST,
                GitReviewRemovedListArgs,
                params,
                cx
            );
            let read = call.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(read) => this.entries = read.entries,
                    Err(error) => {
                        kira_core::log::warn("review", "removed lines read failed", Some(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn dismiss(&mut self, id: String, cx: &mut Context<Self>) {
        if self.dismissing(&id) {
            return;
        }
        self.dismissing.push(id.clone());
        self.dismiss_failed = false;
        let params = gitrpc::ReviewRemovedDismissParams {
            repo_id: self.target.repo_id.clone(),
            branch: self.target.branch.clone(),
            ids: vec![id.clone()],
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_REMOVED_DISMISS,
            GitReviewRemovedDismissArgs,
            params,
            cx
        );
        cx.spawn(async move |this, cx| {
            let done = call.await;
            this.update(cx, |this, cx| {
                this.dismissing.retain(|d| *d != id);
                match done {
                    Ok(_) => {
                        this.entries.retain(|e| e.id != id);
                        this.reload(cx);
                    }
                    Err(error) => {
                        this.dismiss_failed = true;
                        kira_core::log::warn("review", "dismiss failed", Some(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
