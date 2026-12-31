//! The review comments of a branch.

use std::collections::HashMap;

use gpui::{App, Context, Entity, EventEmitter, Subscription, Task};
use kira_backend::CallError;
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_query::error::error_text;
use kira_wire::gitrpc;
use kira_wire::gitsession::CommentEntry;

use crate::client::GitWindow;
use crate::review_repaint::{Repaint, ReviewRepaint};
use crate::scope::{TargetListing, follows_refs, on_refs_changed, request, target_slots};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub repo_id: String,
    pub branch: String,
}

/// Where a comment stands, as every surface words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentState {
    Open,
    /// Sent and not answered.
    Sent,
    /// The agent replied and left it for the user.
    Answered,
    Resolved,
}

impl CommentState {
    pub fn of(comment: &CommentEntry) -> Self {
        if comment.state == "addressed" {
            Self::Resolved
        } else if let Some(sent) = comment.sent_at {
            // A reply older than the send answered an earlier one.
            match comment.replies.last() {
                Some(r) if r.author == "agent" && r.at >= sent => Self::Answered,
                _ => Self::Sent,
            }
        } else {
            Self::Open
        }
    }

    pub fn label(self) -> Message {
        match self {
            Self::Open => common::ACTION_OPEN_LABEL,
            Self::Sent => common::REVIEW_THREAD_STATE_SENT_LABEL,
            Self::Answered => common::REVIEW_THREAD_STATE_ANSWERED_LABEL,
            Self::Resolved => common::REVIEW_THREAD_STATE_RESOLVED_LABEL,
        }
    }

    /// The state a press of the state button asks for.
    pub fn toggled(self) -> &'static str {
        match self {
            Self::Resolved => "open",
            _ => "addressed",
        }
    }
}

/// Whether the comment goes out with the next send.
pub fn is_unsent(comment: &CommentEntry) -> bool {
    comment.state == "open" && comment.sent_at.is_none()
}

/// The word over a reply.
pub fn author_label(author: &str) -> Message {
    match author {
        "agent" => common::ORIGIN_AGENT_LABEL,
        _ => common::PICKER_YOU_LABEL,
    }
}

/// The review comments of one file-bearing branch, resolved against `at` when it is set.
pub fn list(
    window: &Entity<GitWindow>,
    target: Target,
    at: String,
    cx: &mut App,
) -> Task<Result<Vec<CommentEntry>, CallError>> {
    let params = gitrpc::ReviewCommentListParams {
        repo_id: target.repo_id,
        branch: target.branch,
        at,
    };
    let call = request!(
        window,
        GIT_SERVICE_REVIEW_COMMENT_LIST,
        GitReviewCommentListArgs,
        params,
        cx
    );
    cx.spawn(async move |_| Ok(call.await?.comments))
}

/// A write that tells every open surface of `target` once it lands.
fn written<T: 'static>(
    call: Task<Result<T, CallError>>,
    target: Target,
    cx: &mut App,
) -> Task<Result<(), CallError>> {
    cx.spawn(async move |cx| {
        call.await?;
        cx.update(|cx| {
            let Target { repo_id, branch } = target;
            ReviewRepaint::emit(Repaint::Comments { repo_id, branch }, cx);
        });
        Ok(())
    })
}

/// One write of a comment: the call, then the repaint of its branch.
macro_rules! comment_write {
    ($name:ident, $params:ident, $method:ident, $args:ident) => {
        pub fn $name(
            window: &Entity<GitWindow>,
            params: gitrpc::$params,
            cx: &mut App,
        ) -> Task<Result<(), CallError>> {
            let target = Target {
                repo_id: params.repo_id.clone(),
                branch: params.branch.clone(),
            };
            let call = request!(window, $method, $args, params, cx);
            written(call, target, cx)
        }
    };
}

comment_write!(
    add,
    ReviewCommentAddParams,
    GIT_SERVICE_REVIEW_COMMENT_ADD,
    GitReviewCommentAddArgs
);
comment_write!(
    edit,
    ReviewCommentEditParams,
    GIT_SERVICE_REVIEW_COMMENT_EDIT,
    GitReviewCommentEditArgs
);
comment_write!(
    reply,
    ReviewCommentReplyParams,
    GIT_SERVICE_REVIEW_COMMENT_REPLY,
    GitReviewCommentReplyArgs
);
comment_write!(
    set_state,
    ReviewCommentSetStateParams,
    GIT_SERVICE_REVIEW_COMMENT_SET_STATE,
    GitReviewCommentSetStateArgs
);
comment_write!(
    remove,
    ReviewCommentRemoveParams,
    GIT_SERVICE_REVIEW_COMMENT_REMOVE,
    GitReviewCommentRemoveArgs
);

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
    /// The state write of each comment that has had one.
    states: HashMap<String, AsyncAction>,
    _changed: Subscription,
    _written: Subscription,
}

impl EventEmitter<Announced> for ReviewComments {}

follows_refs!(ReviewComments, |this| this
    .target
    .as_ref()
    .map(|t| t.repo_id.as_str()));

impl TargetListing for ReviewComments {
    type Target = Target;
    type Read = Vec<CommentEntry>;

    target_slots!();

    fn fetch(&self, target: Target, cx: &mut Context<Self>) -> Task<Result<Self::Read, CallError>> {
        list(&self.window, target, String::new(), cx)
    }

    fn listed(&mut self, read: Self::Read, _: &mut Context<Self>) {
        self.comments = read;
    }
}

impl ReviewComments {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_refs_changed(cx);
        let bus = ReviewRepaint::bus(cx);
        let written = cx.subscribe(&bus, |this: &mut Self, _, repaint: &Repaint, cx| {
            if let Repaint::Comments { repo_id, branch } = repaint
                && this
                    .target
                    .as_ref()
                    .is_some_and(|t| t.repo_id == *repo_id && t.branch == *branch)
            {
                this.reload(cx);
            }
        });
        Self {
            window,
            target: None,
            comments: Vec::new(),
            load_error: None,
            confirming_clear: false,
            announcement: String::new(),
            loading: None,
            writing: None,
            states: HashMap::new(),
            _changed: changed,
            _written: written,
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

    /// The state write of one comment: whether it runs, and what it failed with.
    pub fn state_write(&self, id: &str) -> Option<&AsyncAction> {
        self.states.get(id)
    }

    /// Resolves or reopens one comment.
    pub fn set_comment_state(&mut self, id: String, state: &str, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let params = gitrpc::ReviewCommentSetStateParams {
            repo_id: target.repo_id,
            branch: target.branch,
            id: id.clone(),
            state: state.to_owned(),
        };
        let window = self.window.clone();
        // Its repaint reads the list again, here and in every open diff.
        self.states.entry(id.clone()).or_default().run(
            cx,
            move |this: &mut Self| this.states.entry(id.clone()).or_default(),
            move |cx| set_state(&window, params, cx),
            |(), _, _| {},
        );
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
        self.comments.clear();
        self.states.clear();
        self.confirming_clear = false;
        self.retarget(target, cx);
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.read_target(cx);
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
        // Its repaint reads the list again, here and in every open diff.
        let call = remove(&self.window, params, cx);
        self.writing = Some(cx.spawn(async move |this, cx| {
            let done = call.await;
            this.update(cx, |this, cx| {
                this.writing = None;
                match done {
                    Ok(()) => this.comments.retain(|c| c.id != id),
                    Err(error) => this.announce(error_text(&error), cx),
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
        let repaint = Repaint::Comments {
            repo_id: target.repo_id.clone(),
            branch: target.branch.clone(),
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
                        ReviewRepaint::emit(repaint, cx);
                    }
                    Err(error) => this.announce(error_text(&error), cx),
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
