//! A file of the branch's worktree, read, saved and blamed through the task service.

use gpui::{App, AppContext as _};
use kira_query::client::{self, CallError};
use kira_query::key::Prefix;
use kira_review::blame::{BlameSource, Blaming};
use kira_review::file_io::{FileIo, Reading, Writing};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_TASK_FILE_BLAME, ADE_TASK_SERVICE_TASK_FILE_READ,
    ADE_TASK_SERVICE_TASK_FILE_WRITE, ADE_TASK_SERVICE_TASK_FILES_STATUS, AdeTaskFileArgs,
    AdeTaskFileBlameArgs, AdeTaskFileWriteArgs,
};

#[derive(Clone)]
pub(super) struct TaskFileIo {
    pub(super) branch_id: String,
    pub(super) path: String,
}

impl FileIo for TaskFileIo {
    fn read(&self, cx: &mut App) -> Reading {
        let args = AdeTaskFileArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
            if_stat: None,
        };
        let call = client::call(ADE_TASK_SERVICE_TASK_FILE_READ, (args,), cx);
        cx.background_spawn(call.wait())
    }

    fn write(&self, text: String, base_hash: String, cx: &mut App) -> Writing {
        let args = AdeTaskFileWriteArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
            text,
            base_hash,
        };
        let call = client::call(ADE_TASK_SERVICE_TASK_FILE_WRITE, (args,), cx);
        cx.spawn(async move |cx| {
            let written = call.wait().await?;
            cx.update(|cx| {
                let status = Prefix::method(ADE_TASK_SERVICE_TASK_FILES_STATUS);
                client::invalidate(&status, cx);
            });
            Ok::<_, CallError>(written.hash)
        })
    }
}

impl BlameSource for TaskFileIo {
    fn line(&self, line: u32, cx: &mut App) -> Blaming {
        let args = AdeTaskFileBlameArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
            line: i64::from(line),
        };
        let call = client::call(ADE_TASK_SERVICE_TASK_FILE_BLAME, (args,), cx);
        cx.background_spawn(async move { call.wait().await.ok() })
    }

    /// No repository events reach a task worktree; a save reads the lines anew.
    fn repo_id(&self) -> &str {
        ""
    }
}
