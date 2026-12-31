//! Where a diff's review reads and writes: the commits of a branch, or its worktree.

use kira_query::client::CallError;
use kira_query::error::error_text;
use std::rc::Rc;

use gpui::{App, AsyncApp, Entity, Task};
use kira_git_state::client::{GitWindow, RepoHold};
use kira_git_state::review_comments::{self, Target};
use kira_git_state::review_files;
use kira_git_state::review_ranges::{self, hunk_change_block, normalize_ranges};
use kira_git_state::review_repaint::{MarkScope, Repaint};
use kira_wire::bridge;
use kira_wire::codeworkspace::DiffContent;
use kira_wire::gitreview::LineRange;
use kira_wire::gitrpc;
use kira_wire::gitsession::CommentEntry;
use kira_wire::porcelain::{DiffLineKind, FileDiffBody, FileDiffBodyKind};

pub type Write = Task<Result<(), String>>;

/// Why a mark was not taken.
pub struct MarkError {
    pub message: String,
    /// The file moved on since it was read, so the mark spoke of other lines.
    pub moved: bool,
}

pub struct Draft {
    pub range: LineRange,
    pub body: String,
    /// `question` or `change`.
    pub kind: &'static str,
}

/// What a change elsewhere touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Concern {
    Diff,
    Comments,
}

/// The reviewed state of the file shown.
#[derive(Default)]
pub struct Reviewed {
    pub hunks: Vec<review_ranges::LineRange>,
    /// Where each of `hunks` starts, in the diff's own order.
    pub starts: Vec<HunkStart>,
    pub ranges: Vec<review_ranges::LineRange>,
    pub line_count: u32,
}

/// The first changed line of a hunk: a removed one of the left side, or an added one.
#[derive(Clone, Copy)]
pub enum HunkStart {
    Removed(u32),
    Added(u32),
}

pub enum Loaded {
    /// The branch has no base to compare with.
    NoBase,
    Diff(Reviewed),
}

fn number(line: i64) -> u32 {
    u32::try_from(line).unwrap_or(0)
}

/// What a read of the diff says about the file.
pub(super) fn reviewed(body: &FileDiffBody, ranges: &[LineRange], line_count: i64) -> Reviewed {
    let ranges: Vec<_> = ranges
        .iter()
        .map(|r| review_ranges::LineRange {
            start: number(r.start),
            end: number(r.end),
        })
        .collect();
    let mut read = Reviewed {
        ranges: normalize_ranges(&ranges),
        line_count: number(line_count),
        ..Reviewed::default()
    };
    if body.kind != FileDiffBodyKind::TEXT {
        return read;
    }
    for hunk in &body.hunks {
        let block = hunk_change_block(hunk.lines.iter().map(|line| {
            (
                line.kind == DiffLineKind::CONTEXT,
                line.new_line.map(number),
            )
        }));
        let start = hunk.lines.iter().find_map(|line| {
            if line.kind == DiffLineKind::DEL {
                line.old_line.map(|old| HunkStart::Removed(number(old)))
            } else if line.kind == DiffLineKind::ADD {
                line.new_line.map(|new| HunkStart::Added(number(new)))
            } else {
                None
            }
        });
        if let (Some(block), Some(start)) = (block, start) {
            read.hunks.push(block);
            read.starts.push(start);
        }
    }
    read
}

/// The branch a source's comments are written on.
pub struct Reviewing<'a> {
    pub git: &'a Entity<GitWindow>,
    /// The git repository's id.
    pub repo_id: &'a str,
    pub branch: &'a str,
    /// Which marks the diff shows.
    pub scope: MarkScope,
}

pub trait ReviewSource {
    fn reviewing(&self) -> Reviewing<'_>;
    /// The branch under review, as texts name it.
    fn branch(&self) -> &str {
        self.reviewing().branch
    }
    /// The commit a change request comment must match; `None` for uncommitted lines.
    fn tip(&self) -> Option<&str>;
    fn path(&self) -> &str;
    /// The diff now on screen.
    fn shown(&self, _diff: &DiffContent) {}
    /// The reviewed state of this file.
    fn diff(&self, cx: &mut App) -> Task<Result<Loaded, String>>;
    /// Marks lines of the right side.
    fn mark(&self, range: LineRange, reviewed: bool, cx: &mut App) -> Task<Result<(), MarkError>>;
    /// The comments of this file.
    fn comments(&self, cx: &mut App) -> Task<Result<Vec<CommentEntry>, String>>;
    fn add(&self, draft: Draft, cx: &mut App) -> Write;
    fn edit(&self, id: String, body: String, kind: &'static str, cx: &mut App) -> Write {
        let at = self.reviewing();
        let params = gitrpc::ReviewCommentEditParams {
            repo_id: at.repo_id.to_owned(),
            branch: at.branch.to_owned(),
            id,
            body,
            kind: kind.to_owned(),
        };
        let edited = review_comments::edit(at.git, params, cx);
        said(edited, cx)
    }
    fn reply(&self, id: String, body: String, cx: &mut App) -> Write {
        let at = self.reviewing();
        let params = gitrpc::ReviewCommentReplyParams {
            repo_id: at.repo_id.to_owned(),
            branch: at.branch.to_owned(),
            id,
            body,
        };
        let replied = review_comments::reply(at.git, params, cx);
        said(replied, cx)
    }
    fn set_state(&self, id: String, state: &'static str, cx: &mut App) -> Write {
        let at = self.reviewing();
        let params = gitrpc::ReviewCommentSetStateParams {
            repo_id: at.repo_id.to_owned(),
            branch: at.branch.to_owned(),
            id,
            state: state.to_owned(),
        };
        let set = review_comments::set_state(at.git, params, cx);
        said(set, cx)
    }
    fn remove(&self, id: String, cx: &mut App) -> Write {
        let at = self.reviewing();
        let params = gitrpc::ReviewCommentRemoveParams {
            repo_id: at.repo_id.to_owned(),
            branch: at.branch.to_owned(),
            id,
        };
        let removed = review_comments::remove(at.git, params, cx);
        said(removed, cx)
    }
    fn concerns(&self, repaint: &Repaint) -> Option<Concern> {
        let at = self.reviewing();
        match repaint {
            Repaint::Mark {
                scope,
                repo_id,
                branch,
                paths,
            } if *scope == at.scope
                && repo_id == at.repo_id
                && branch == at.branch
                && paths.iter().any(|path| path == self.path()) =>
            {
                Some(Concern::Diff)
            }
            Repaint::Comments { repo_id, branch }
                if repo_id == at.repo_id && branch == at.branch =>
            {
                Some(Concern::Comments)
            }
            _ => None,
        }
    }
}

/// The diff of two commits of a branch.
pub struct CommittedSource {
    pub git: Entity<GitWindow>,
    pub hold: Rc<RepoHold>,
    /// The git repository's id.
    pub repo_id: String,
    pub branch: String,
    pub tip: String,
    /// The revision the left side shows.
    pub left: String,
    pub path: String,
}

pub(super) fn said(task: Task<Result<(), CallError>>, cx: &mut App) -> Write {
    cx.background_executor()
        .spawn(async move { task.await.map_err(|error| error_text(&error)) })
}

impl ReviewSource for CommittedSource {
    fn reviewing(&self) -> Reviewing<'_> {
        Reviewing {
            git: &self.git,
            repo_id: &self.repo_id,
            branch: &self.branch,
            scope: MarkScope::Commit,
        }
    }

    fn tip(&self) -> Option<&str> {
        Some(&self.tip)
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn diff(&self, cx: &mut App) -> Task<Result<Loaded, String>> {
        let opened = self.hold.opened();
        let git = self.git.clone();
        let (repo_id, branch) = (self.repo_id.clone(), self.branch.clone());
        let (left, path) = (self.left.clone(), self.path.clone());
        cx.spawn(async move |cx| {
            opened.await;
            let params = gitrpc::ReviewResolveBaseParams {
                repo_id: repo_id.clone(),
                branch: branch.clone(),
                base: None,
            };
            let resolved = cx.update(|cx| {
                git.update(cx, |git, cx| {
                    git.call(
                        bridge::GIT_SERVICE_REVIEW_RESOLVE_BASE,
                        move |window_key| bridge::GitReviewResolveBaseArgs { window_key, params },
                        cx,
                    )
                })
            });
            let Some(base) = resolved.await.map_err(|error| error_text(&error))?.base else {
                return Ok(Loaded::NoBase);
            };
            let read = |mode: &str, cx: &mut AsyncApp| {
                let params = gitrpc::ReviewFileDiffParams {
                    repo_id: repo_id.clone(),
                    branch: branch.clone(),
                    base: base.clone(),
                    path: path.clone(),
                    mode: mode.to_owned(),
                };
                cx.update(|cx| {
                    git.update(cx, |git, cx| {
                        git.call(
                            bridge::GIT_SERVICE_REVIEW_FILE_DIFF,
                            move |window_key| bridge::GitReviewFileDiffArgs { window_key, params },
                            cx,
                        )
                    })
                })
            };
            let mut diff = read("sinceReview", cx)
                .await
                .map_err(|error| error_text(&error))?;
            // A review newer than the left side shown: compare the whole range instead.
            if diff.reviewed_at_sha.as_ref().is_some_and(|at| *at != left) {
                diff = read("range", cx)
                    .await
                    .map_err(|error| error_text(&error))?;
            }
            Ok(Loaded::Diff(reviewed(
                &diff.body,
                &diff.reviewed_ranges,
                diff.line_count,
            )))
        })
    }

    fn mark(&self, range: LineRange, reviewed: bool, cx: &mut App) -> Task<Result<(), MarkError>> {
        let params = gitrpc::ReviewMarkParams {
            repo_id: self.repo_id.clone(),
            branch: self.branch.clone(),
            path: self.path.clone(),
            reviewed,
            ranges: Some(vec![range]),
        };
        let marked = review_files::mark_lines(&self.git, params, cx);
        cx.background_executor().spawn(async move {
            marked.await.map_err(|error| MarkError {
                message: error_text(&error),
                moved: false,
            })
        })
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
            let mut comments = listed.await.map_err(|error| error_text(&error))?;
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
}
