//! Where a diff's review reads and writes: the commits of a branch, or its worktree.

use std::rc::Rc;

use gpui::{App, Entity, Task};
use kira_git_state::client::{GitWindow, RepoHold};
use kira_git_state::review_comments::{self, Target};
use kira_git_state::review_repaint::Repaint;
use kira_wire::gitreview::LineRange;
use kira_wire::gitrpc;
use kira_wire::gitsession::CommentEntry;

pub type Write = Task<Result<(), String>>;

pub struct Draft {
    pub range: LineRange,
    pub body: String,
    /// `question` or `change`.
    pub kind: &'static str,
}

/// What a change elsewhere touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Concern {
    Comments,
}

pub trait ReviewSource {
    /// The branch under review, as texts name it.
    fn branch(&self) -> &str;
    /// The commit a change request comment must match; `None` for uncommitted lines.
    fn tip(&self) -> Option<&str>;
    fn path(&self) -> &str;
    /// The comments of this file.
    fn comments(&self, cx: &mut App) -> Task<Result<Vec<CommentEntry>, String>>;
    fn add(&self, draft: Draft, cx: &mut App) -> Write;
    fn edit(&self, id: String, body: String, kind: &'static str, cx: &mut App) -> Write;
    fn set_state(&self, id: String, state: &'static str, cx: &mut App) -> Write;
    fn remove(&self, id: String, cx: &mut App) -> Write;
    fn concerns(&self, repaint: &Repaint) -> Option<Concern>;
}

/// The diff of two commits of a branch.
pub struct CommittedSource {
    pub git: Entity<GitWindow>,
    pub hold: Rc<RepoHold>,
    /// The git repository's id.
    pub repo_id: String,
    pub branch: String,
    pub tip: String,
    pub path: String,
}

fn said<E: std::fmt::Display + Send + 'static>(task: Task<Result<(), E>>, cx: &mut App) -> Write {
    cx.background_executor()
        .spawn(async move { task.await.map_err(|error| error.to_string()) })
}

impl ReviewSource for CommittedSource {
    fn branch(&self) -> &str {
        &self.branch
    }

    fn tip(&self) -> Option<&str> {
        Some(&self.tip)
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn comments(&self, cx: &mut App) -> Task<Result<Vec<CommentEntry>, String>> {
        let opened = self.hold.opened();
        let git = self.git.clone();
        let target = Target {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
        };
        let (at, path) = (self.tip.clone(), self.path.clone());
        cx.spawn(async move |cx| {
            opened.await;
            let listed = cx.update(|cx| review_comments::list(&git, target, at, cx));
            let mut comments = listed.await.map_err(|error| error.to_string())?;
            comments.retain(|c| c.path == path && c.origin != "working");
            Ok(comments)
        })
    }

    fn add(&self, draft: Draft, cx: &mut App) -> Write {
        let params = gitrpc::ReviewCommentAddParams {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
            path: self.path.clone(),
            at: self.tip.clone(),
            range: draft.range,
            body: draft.body,
            kind: draft.kind.to_owned(),
        };
        let added = review_comments::add(&self.git, params, cx);
        said(added, cx)
    }

    fn edit(&self, id: String, body: String, kind: &'static str, cx: &mut App) -> Write {
        let params = gitrpc::ReviewCommentEditParams {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
            id,
            body,
            kind: kind.to_owned(),
        };
        let edited = review_comments::edit(&self.git, params, cx);
        said(edited, cx)
    }

    fn set_state(&self, id: String, state: &'static str, cx: &mut App) -> Write {
        let params = gitrpc::ReviewCommentSetStateParams {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
            id,
            state: state.to_owned(),
        };
        let set = review_comments::set_state(&self.git, params, cx);
        said(set, cx)
    }

    fn remove(&self, id: String, cx: &mut App) -> Write {
        let params = gitrpc::ReviewCommentRemoveParams {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
            id,
        };
        let removed = review_comments::remove(&self.git, params, cx);
        said(removed, cx)
    }

    fn concerns(&self, repaint: &Repaint) -> Option<Concern> {
        match repaint {
            Repaint::Comments { repo_id, branch }
                if *repo_id == self.repo_id && *branch == self.branch =>
            {
                Some(Concern::Comments)
            }
            _ => None,
        }
    }
}
