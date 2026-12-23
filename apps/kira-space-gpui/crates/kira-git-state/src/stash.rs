//! The stash list and the changes of the selected entry.

use gpui::{Context, Entity, Subscription, Task};
use kira_core::log;
use kira_wire::gitrpc;
use kira_wire::porcelain::{FileChange, StashEntry};

use crate::client::GitWindow;
use crate::files::FileCursor;
use crate::scope::{on_repo_changed, request};

pub struct Stashes {
    window: Entity<GitWindow>,
    repo_id: Option<String>,
    entries: Vec<StashEntry>,
    selected_sha: Option<String>,
    changes: Option<Vec<FileChange>>,
    error: Option<String>,
    pub cursor: FileCursor,
    loading: Option<Task<()>>,
    showing: Option<Task<()>>,
    _changed: Subscription,
}

impl Stashes {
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
            entries: Vec::new(),
            selected_sha: None,
            changes: None,
            error: None,
            cursor: FileCursor::default(),
            loading: None,
            showing: None,
            _changed: changed,
        }
    }

    fn clear_selection(&mut self) {
        self.showing = None;
        self.selected_sha = None;
        self.changes = None;
        self.error = None;
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.repo_id = repo_id;
        self.clear_selection();
        if self.repo_id.is_some() {
            self.reload(cx);
        } else {
            self.loading = None;
            self.entries.clear();
            self.cursor.reset();
        }
        cx.notify();
    }

    pub fn entries(&self) -> &[StashEntry] {
        &self.entries
    }

    pub fn selected(&self) -> Option<&StashEntry> {
        let sha = self.selected_sha.as_deref()?;
        self.entries.iter().find(|entry| entry.sha == sha)
    }

    pub fn changes(&self) -> Option<&[FileChange]> {
        self.changes.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_STASH_LIST,
            GitStashListArgs,
            gitrpc::StashListParams { repo_id },
            cx
        );
        self.loading = Some(cx.spawn(async move |this, cx| match call.await {
            Ok(listed) => {
                this.update(cx, |this, cx| {
                    this.entries = listed.entries;
                    cx.notify();
                })
                .ok();
            }
            Err(error) => log::warn("gitStash", "stash.list failed", Some(&error)),
        }));
    }

    pub fn select(&mut self, sha: Option<String>, cx: &mut Context<Self>) {
        if sha == self.selected_sha {
            return;
        }
        self.clear_selection();
        self.cursor.reset();
        self.selected_sha = sha.clone();
        cx.notify();
        let (Some(sha), Some(repo_id)) = (sha, self.repo_id.clone()) else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_STASH_SHOW,
            GitStashShowArgs,
            gitrpc::StashShowParams { repo_id, sha },
            cx
        );
        self.showing = Some(cx.spawn(async move |this, cx| {
            let shown = call.await;
            this.update(cx, |this, cx| {
                match shown {
                    Ok(shown) => this.changes = Some(shown.changes),
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}
