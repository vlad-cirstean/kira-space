//! The review of one uncommitted file of a task branch's worktree.

use kira_query::error::error_text;
use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Entity, Task};
use kira_core::behaviour::action::is_conflict;
use kira_git_state::client::{GitWindow, RepoHold};
use kira_git_state::review_repaint::{MarkScope, Repaint, ReviewRepaint};
use kira_query::client;
use kira_query::key::Prefix;
use kira_wire::adewire::{
    BranchArgs, ReviewWorkingCommentAddArgs, ReviewWorkingDiffArgs, ReviewWorkingMarkArgs,
};
use kira_wire::bridge;
use kira_wire::codeworkspace::DiffContent;
use kira_wire::gitreview::{CommentAnchor, LineRange};
use kira_wire::gitsession::CommentEntry;

use super::source::{Draft, Loaded, MarkError, ReviewSource, Reviewing, Write, reviewed};

pub struct WorkingSource {
    pub git: Entity<GitWindow>,
    /// Kept so the comment writes have their repository open.
    pub hold: Rc<RepoHold>,
    /// The git repository's id.
    pub repo_id: String,
    pub branch_id: String,
    pub branch: String,
    pub path: String,
    /// The hash of the worktree text on screen; a write of an older one is refused.
    pub hash: RefCell<String>,
}

/// The uncommitted list and diffs read again.
fn read_again(cx: &mut App) {
    client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_REVIEW_WORKING), cx);
    client::invalidate(
        &Prefix::method(bridge::ADE_TASK_SERVICE_REVIEW_WORKING_DIFF),
        cx,
    );
}

/// Tells every surface of the file that its worktree review moved.
fn moved(repo_id: String, branch: String, path: String, cx: &mut App) {
    read_again(cx);
    let paths = vec![path];
    let scope = MarkScope::Working;
    ReviewRepaint::emit(
        Repaint::Mark {
            scope,
            repo_id,
            branch,
            paths,
        },
        cx,
    );
}

impl WorkingSource {
    fn file(&self) -> (String, String, String) {
        (self.repo_id.clone(), self.branch.clone(), self.path.clone())
    }
}

impl ReviewSource for WorkingSource {
    fn reviewing(&self) -> Reviewing<'_> {
        Reviewing {
            git: &self.git,
            repo_id: &self.repo_id,
            branch: &self.branch,
            scope: MarkScope::Working,
        }
    }

    fn tip(&self) -> Option<&str> {
        None
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn shown(&self, diff: &DiffContent) {
        *self.hash.borrow_mut() = diff.content_hash.clone();
    }

    fn diff(&self, cx: &mut App) -> Task<Result<Loaded, String>> {
        let args = ReviewWorkingDiffArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_REVIEW_WORKING_FILE, (args,), cx);
        cx.background_executor().spawn(async move {
            let file = call.wait().await.map_err(|error| error_text(&error))?;
            Ok(Loaded::Diff(reviewed(
                &file.body,
                &file.reviewed_ranges,
                file.line_count,
            )))
        })
    }

    fn mark(&self, range: LineRange, reviewed: bool, cx: &mut App) -> Task<Result<(), MarkError>> {
        let hash = self.hash.borrow().clone();
        let content_hashes = (!hash.is_empty()).then(|| (self.path.clone(), hash));
        let args = ReviewWorkingMarkArgs {
            branch_id: self.branch_id.clone(),
            paths: vec![self.path.clone()],
            reviewed,
            ranges: Some(vec![range]),
            content_hashes: content_hashes.into_iter().collect(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_REVIEW_WORKING_MARK, (args,), cx);
        let (repo_id, branch, path) = self.file();
        cx.spawn(async move |cx| {
            let answer = call.wait().await;
            let refused = answer.as_ref().err().map(|error| MarkError {
                message: error_text(error),
                moved: is_conflict(error),
            });
            if refused.as_ref().is_none_or(|refused| refused.moved) {
                cx.update(|cx| moved(repo_id, branch, path, cx));
            }
            refused.map_or(Ok(()), Err)
        })
    }

    fn comments(&self, cx: &mut App) -> Task<Result<Vec<CommentEntry>, String>> {
        let args = BranchArgs {
            branch_id: self.branch_id.clone(),
        };
        let call = client::call(
            bridge::ADE_TASK_SERVICE_REVIEW_WORKING_COMMENTS,
            (args,),
            cx,
        );
        let path = self.path.clone();
        cx.background_executor().spawn(async move {
            let mut comments = call
                .wait()
                .await
                .map_err(|error| error_text(&error))?
                .comments;
            // A removed comment has no line here; the Comments pane still lists it.
            comments.retain(|c| {
                c.path == path
                    && c.origin == "working"
                    && (c.anchor == CommentAnchor::EXACT || c.anchor == CommentAnchor::PROJECTED)
            });
            Ok(comments)
        })
    }

    fn add(&self, draft: Draft, cx: &mut App) -> Write {
        let args = ReviewWorkingCommentAddArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
            range: draft.range,
            body: draft.body,
            kind: draft.kind.to_owned(),
            content_hash: self.hash.borrow().clone(),
        };
        let call = client::call(
            bridge::ADE_TASK_SERVICE_REVIEW_WORKING_COMMENT_ADD,
            (args,),
            cx,
        );
        let (repo_id, branch, path) = self.file();
        cx.spawn(async move |cx| match call.wait().await {
            Ok(_) => {
                cx.update(|cx| {
                    ReviewRepaint::emit(Repaint::Comments { repo_id, branch }, cx);
                });
                Ok(())
            }
            Err(error) => {
                if is_conflict(&error) {
                    cx.update(|cx| moved(repo_id, branch, path, cx));
                }
                Err(error_text(&error))
            }
        })
    }
}
