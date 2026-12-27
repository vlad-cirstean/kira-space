//! The working tree's changed files, read while its row is selected.

use gpui::{Context, Entity, Subscription, Task};
use kira_wire::gitrpc;
use kira_wire::porcelain::FileChange;

use crate::client::GitWindow;
use crate::files::FileCursor;
use crate::scope::{on_repo_changed, reading, request};

pub struct Working {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    selected: bool,
    files: Vec<FileChange>,
    error: Option<String>,
    pub cursor: FileCursor,
    reading: Option<Task<()>>,
    _changed: Subscription,
}

impl Working {
    pub fn new(window: Entity<GitWindow>, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, _, cx| this.refresh(cx),
        );
        Self {
            window,
            repo_id: None,
            selected: false,
            files: Vec::new(),
            error: None,
            cursor: FileCursor::default(),
            reading: None,
            _changed: changed,
        }
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>) {
        self.repo_id = repo_id;
    }

    pub fn selected(&self) -> bool {
        self.selected
    }

    pub fn files(&self) -> &[FileChange] {
        &self.files
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn select(&mut self, selected: bool, cx: &mut Context<Self>) {
        self.reading = None;
        self.selected = selected;
        self.files.clear();
        self.error = None;
        self.cursor.reset();
        self.refresh(cx);
        cx.notify();
    }

    /// Reads the files again while selected.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone().filter(|_| self.selected) else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_WORKING_DETAIL,
            GitWorkingDetailArgs,
            gitrpc::WorkingDetailParams { repo_id },
            cx
        );
        self.reading = Some(reading(call, cx, |this: &mut Self, read, _| match read {
            Ok(detail) => this.files = detail.files,
            Err(error) => this.error = Some(error),
        }));
    }
}

#[cfg(test)]
#[path = "working_tests.rs"]
mod tests;
