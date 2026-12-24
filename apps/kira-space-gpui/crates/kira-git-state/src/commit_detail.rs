//! The selected commit's detail, against one of its parents.

use std::rc::Rc;

use gpui::{Context, Entity, Task};
use kira_wire::gitrpc;
use kira_wire::porcelain::CommitDetail;

use crate::client::GitWindow;
use crate::files::FileCursor;
use crate::scope::{reading, request};

pub struct Detail {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    sha: Option<String>,
    parent: i64,
    detail: Option<Rc<CommitDetail>>,
    error: Option<String>,
    pub cursor: FileCursor,
    reading: Option<Task<()>>,
}

impl Detail {
    pub fn new(window: Entity<GitWindow>) -> Self {
        Self {
            window,
            repo_id: None,
            sha: None,
            parent: 0,
            detail: None,
            error: None,
            cursor: FileCursor::default(),
            reading: None,
        }
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        if self.repo_id == repo_id {
            return;
        }
        self.repo_id = repo_id;
        self.detail = None;
        self.error = None;
        self.read(cx);
        cx.notify();
    }

    pub fn sha(&self) -> Option<&str> {
        self.sha.as_deref()
    }

    pub fn parent(&self) -> i64 {
        self.parent
    }

    pub fn detail(&self) -> Option<&Rc<CommitDetail>> {
        self.detail.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn select(&mut self, sha: Option<String>, cx: &mut Context<Self>) {
        self.reading = None;
        self.sha = sha;
        self.parent = 0;
        self.detail = None;
        self.error = None;
        self.cursor.reset();
        self.read(cx);
        cx.notify();
    }

    pub fn set_parent(&mut self, parent: i64, cx: &mut Context<Self>) {
        if self.parent == parent {
            return;
        }
        self.parent = parent;
        self.cursor.reset();
        self.read(cx);
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let (Some(repo_id), Some(sha)) = (self.repo_id.clone(), self.sha.clone()) else {
            return;
        };
        self.error = None;
        let params = gitrpc::CommitDetailParams {
            repo_id,
            sha,
            parent_index: Some(self.parent),
        };
        let call = request!(
            self.window,
            GIT_SERVICE_COMMIT_DETAIL,
            GitCommitDetailArgs,
            params,
            cx
        );
        self.reading = Some(reading(call, cx, |this: &mut Self, read, _| match read {
            Ok(detail) => this.detail = Some(Rc::new(detail)),
            Err(error) => this.error = Some(error),
        }));
    }
}
