//! The review comments of a branch.

use gpui::{Context, Entity, EventEmitter, Subscription, Task};
use kira_backend::CallError;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::git;
use kira_wire::gitrpc;
use kira_wire::gitsession::CommentEntry;

use crate::client::GitWindow;
use crate::scope::{on_repo_changed, request};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub repo_id: String,
    pub branch: String,
}

/// Something was said; the view announces `ReviewComments::announcement`.
pub struct Announced;

pub struct ReviewComments {
    window: Entity<GitWindow>,
    target: Option<Target>,
    comments: Vec<CommentEntry>,
    load_error: Option<String>,
    confirming_clear: bool,
    announcement: String,
    loading: Option<Task<()>>,
    writing: Option<Task<()>>,
    _changed: Subscription,
}

impl EventEmitter<Announced> for ReviewComments {}

impl ReviewComments {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.target.as_ref().map(|t| t.repo_id.as_str()),
            |this, kind, cx| {
                if kind == "refsChanged" {
                    this.reload(cx);
                }
            },
        );
        Self {
            window,
            target: None,
            comments: Vec::new(),
            load_error: None,
            confirming_clear: false,
            announcement: String::new(),
            loading: None,
            writing: None,
            _changed: changed,
        }
    }

    pub fn comments(&self) -> &[CommentEntry] {
        &self.comments
    }

    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// A removal or a clear is running.
    pub fn pending(&self) -> bool {
        self.writing.is_some()
    }

    pub fn confirming_clear(&self) -> bool {
        self.confirming_clear
    }

    pub fn announcement(&self) -> &str {
        &self.announcement
    }

    fn announce(&mut self, text: String, cx: &mut Context<Self>) {
        self.announcement = text;
        cx.emit(Announced);
    }

    pub fn set_target(&mut self, target: Option<Target>, cx: &mut Context<Self>) {
        self.loading = None;
        self.writing = None;
        self.target = target;
        self.comments.clear();
        self.load_error = None;
        self.confirming_clear = false;
        self.reload(cx);
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let params = gitrpc::ReviewCommentListParams {
            repo_id: target.repo_id,
            branch: target.branch,
            at: String::new(),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_COMMENT_LIST,
            GitReviewCommentListArgs,
            params,
            cx
        );
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = call.await;
            this.update(cx, |this, cx| {
                this.loading = None;
                match read {
                    Ok(read) => this.comments = read.comments,
                    Err(error) => this.load_error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone().filter(|_| self.writing.is_none()) else {
            return;
        };
        let params = gitrpc::ReviewCommentRemoveParams {
            repo_id: target.repo_id,
            branch: target.branch,
            id: id.clone(),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_COMMENT_REMOVE,
            GitReviewCommentRemoveArgs,
            params,
            cx
        );
        self.writing = Some(cx.spawn(async move |this, cx| {
            let done = call.await;
            this.update(cx, |this, cx| {
                this.writing = None;
                match done {
                    Ok(_) => this.comments.retain(|c| c.id != id),
                    Err(error) => this.announce(error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn set_confirming_clear(&mut self, confirming: bool, cx: &mut Context<Self>) {
        self.confirming_clear = confirming;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone().filter(|_| self.writing.is_none()) else {
            return;
        };
        let params = gitrpc::ReviewCommentClearParams {
            repo_id: target.repo_id,
            branch: target.branch,
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_COMMENT_CLEAR,
            GitReviewCommentClearArgs,
            params,
            cx
        );
        self.writing = Some(cx.spawn(async move |this, cx| {
            let done = call.await;
            this.update(cx, |this, cx| {
                this.writing = None;
                this.confirming_clear = false;
                match done {
                    Ok(cleared) => {
                        this.comments.clear();
                        let text = t(
                            cx,
                            git::REVIEW_COMMENTS_CLEARED_ANNOUNCE,
                            &[("count", Arg::Count(cleared.removed))],
                        );
                        this.announce(text, cx);
                    }
                    Err(error) => this.announce(error.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// The comments as text to copy.
    pub fn export(&mut self, cx: &mut Context<Self>) -> Option<Task<Result<String, CallError>>> {
        let target = self.target.clone()?;
        let params = gitrpc::ReviewCommentExportParams {
            repo_id: target.repo_id,
            branch: target.branch,
            at: String::new(),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REVIEW_COMMENT_EXPORT,
            GitReviewCommentExportArgs,
            params,
            cx
        );
        Some(cx.spawn(async move |_, _| call.await.map(|r| r.text)))
    }
}
