//! The reads a diff works over: HEAD against the worktree, two revisions, or a task branch's
//! uncommitted file.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use kira_git_state::client::{GitWindow, RepoHold};
use kira_query::client::{self, CallError};
use kira_wire::adewire::ReviewWorkingDiffArgs;
use kira_wire::bridge::{self, CodeWorkspaceReadFileArgs, GitReviewSnapshotArgs};
use kira_wire::codeworkspace::{DiffContent, DiffSide};
use kira_wire::gitrpc::ReviewSnapshotParams;
use kira_wire::gitsession::BlobResult;

use crate::file_io::read_revision;

pub type Sides = Task<Result<DiffContent, CallError>>;

pub trait DiffIo: 'static {
    fn read(&self, cx: &mut App) -> Sides;
}

/// HEAD against the worktree of an imported repository.
pub struct HeadDiffIo {
    pub repo_id: String,
    pub path: String,
}

impl DiffIo for HeadDiffIo {
    fn read(&self, cx: &mut App) -> Sides {
        let args = CodeWorkspaceReadFileArgs {
            id: self.repo_id.clone(),
            path: self.path.clone(),
            if_stat: None,
            if_head_oid: String::new(),
        };
        let call = client::call(bridge::CODE_WORKSPACE_SERVICE_READ_DIFF, (args,), cx);
        cx.background_spawn(call.wait())
    }
}

/// Two commits, through the repository `hold` keeps open.
pub struct RevisionDiffIo {
    pub git: Entity<GitWindow>,
    pub hold: Rc<RepoHold>,
    /// The git layer's id of that repository.
    pub repo_id: String,
    pub left: String,
    pub right: String,
    pub path: String,
    /// The reviewed branch: the left side is the text the reviewer saw, when the review stored it.
    pub review_branch: Option<String>,
}

fn side(blob: BlobResult) -> DiffSide {
    DiffSide {
        kind: blob.kind,
        text: blob.content,
        bytes: blob.bytes,
        limit_bytes: blob.limit_bytes,
        ..DiffSide::default()
    }
}

impl DiffIo for RevisionDiffIo {
    fn read(&self, cx: &mut App) -> Sides {
        let read = |rev: &str, cx: &mut App| {
            read_revision(&self.git, &self.hold, &self.repo_id, rev, &self.path, cx)
        };
        let (left, right) = (read(&self.left, cx), read(&self.right, cx));
        let snapshot = self.review_branch.as_ref().map(|branch| {
            let params = ReviewSnapshotParams {
                repo_id: self.repo_id.clone(),
                branch: branch.clone(),
                path: self.path.clone(),
            };
            self.git.update(cx, |git, cx| {
                let call = move |git: &mut GitWindow, cx: &mut Context<GitWindow>| {
                    git.call(
                        bridge::GIT_SERVICE_REVIEW_SNAPSHOT,
                        move |window_key| GitReviewSnapshotArgs { window_key, params },
                        cx,
                    )
                };
                git.held(&self.hold, call, cx)
            })
        });
        let (path, reviewed) = (self.path.clone(), self.left.clone());
        cx.background_spawn(async move {
            let (left, right) = (left.await?, right.await?);
            let seen = match snapshot {
                Some(snapshot) => Some(snapshot.await?),
                None => None,
            };
            // A stored text outlives a rewritten branch that lost the reviewed commit.
            let seen = seen
                .filter(|s| s.kind == "text" && s.reviewed_at_sha.as_ref() == Some(&reviewed))
                .and_then(|s| s.text);
            let head = match seen {
                Some(text) => DiffSide {
                    kind: "found".into(),
                    bytes: text.len() as i64,
                    text,
                    ..DiffSide::default()
                },
                None => side(left),
            };
            Ok(DiffContent {
                path,
                head,
                worktree: side(right),
                ..DiffContent::default()
            })
        })
    }
}

/// An uncommitted file of a task branch's worktree.
pub struct WorkingDiffIo {
    pub branch_id: String,
    pub path: String,
}

impl DiffIo for WorkingDiffIo {
    fn read(&self, cx: &mut App) -> Sides {
        let args = ReviewWorkingDiffArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_REVIEW_WORKING_DIFF, (args,), cx);
        cx.background_spawn(call.wait())
    }
}
