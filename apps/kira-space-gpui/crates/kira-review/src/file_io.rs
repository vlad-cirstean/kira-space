//! What a file view reads and writes through: the same hash-guarded pair for each kind of file.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use kira_git_state::client::{GitWindow, RepoHold};
use kira_query::client::{self, CallError};
use kira_wire::bridge::{
    self, CodeWorkspaceReadFileArgs, CodeWorkspaceWriteFileArgs, GitFileReadArgs,
    OpenedFilesReadArgs, OpenedFilesWriteArgs,
};
use kira_wire::codeworkspace::{EditContent, FileContent, FileStat};
use kira_wire::gitrpc::FileReadParams;
use kira_wire::gitsession::BlobResult;

pub type Reading = Task<Result<FileContent, CallError>>;
pub type Editing = Task<Result<EditContent, CallError>>;
/// The hash of the written bytes.
pub type Writing = Task<Result<String, CallError>>;

pub trait FileIo: 'static {
    fn read(&self, cx: &mut App) -> Reading;
    /// A read a backend may answer `unchanged` while the file still has `stat`.
    fn read_since(&self, _stat: Option<FileStat>, cx: &mut App) -> Reading {
        self.read(cx)
    }
    /// By default the viewer's read, judged by `edit_content`.
    fn read_for_edit(&self, cx: &mut App) -> Editing {
        let read = self.read(cx);
        cx.background_spawn(async move { read.await.map(edit_content) })
    }
    fn write(&self, text: String, base_hash: String, cx: &mut App) -> Writing;
}

/// A file of an imported repository's worktree.
pub struct RepoFileIo {
    pub repo_id: String,
    pub path: String,
}

impl RepoFileIo {
    fn args(&self) -> CodeWorkspaceReadFileArgs {
        CodeWorkspaceReadFileArgs {
            id: self.repo_id.clone(),
            path: self.path.clone(),
            if_stat: None,
            if_head_oid: String::new(),
        }
    }
}

impl FileIo for RepoFileIo {
    fn read(&self, cx: &mut App) -> Reading {
        self.read_since(None, cx)
    }

    fn read_since(&self, stat: Option<FileStat>, cx: &mut App) -> Reading {
        let args = CodeWorkspaceReadFileArgs {
            if_stat: stat,
            ..self.args()
        };
        let call = client::call(bridge::CODE_WORKSPACE_SERVICE_READ_FILE, (args,), cx);
        cx.background_spawn(call.wait())
    }

    fn read_for_edit(&self, cx: &mut App) -> Editing {
        let call = client::call(
            bridge::CODE_WORKSPACE_SERVICE_READ_FILE_FOR_EDIT,
            (self.args(),),
            cx,
        );
        cx.background_spawn(call.wait())
    }

    fn write(&self, text: String, base_hash: String, cx: &mut App) -> Writing {
        let args = CodeWorkspaceWriteFileArgs {
            id: self.repo_id.clone(),
            path: self.path.clone(),
            text,
            base_hash,
        };
        let call = client::call(bridge::CODE_WORKSPACE_SERVICE_WRITE_FILE, (args,), cx);
        cx.background_spawn(async move { call.wait().await.map(|written| written.hash) })
    }
}

/// A file as of one commit, read through the repository `hold` keeps open. Read only.
pub struct RevisionFileIo {
    pub git: Entity<GitWindow>,
    pub hold: Rc<RepoHold>,
    /// The git layer's id of that repository.
    pub repo_id: String,
    pub rev: String,
    pub path: String,
}

/// A file's blob at `rev` of the repository `hold` keeps open.
pub(crate) fn read_revision(
    git: &Entity<GitWindow>,
    hold: &Rc<RepoHold>,
    repo_id: &str,
    rev: &str,
    path: &str,
    cx: &mut App,
) -> Task<Result<BlobResult, CallError>> {
    let params = FileReadParams {
        repo_id: repo_id.to_owned(),
        rev: rev.to_owned(),
        path: path.to_owned(),
    };
    git.update(cx, |git, cx| {
        let call = move |git: &mut GitWindow, cx: &mut Context<GitWindow>| {
            git.call(
                bridge::GIT_SERVICE_FILE_READ,
                move |window_key| GitFileReadArgs { window_key, params },
                cx,
            )
        };
        git.held(hold, call, cx)
    })
}

impl FileIo for RevisionFileIo {
    fn read(&self, cx: &mut App) -> Reading {
        let blob = read_revision(
            &self.git,
            &self.hold,
            &self.repo_id,
            &self.rev,
            &self.path,
            cx,
        );
        cx.background_spawn(async move {
            blob.await.map(|blob| FileContent {
                kind: blob.kind,
                text: blob.content,
                bytes: blob.bytes,
                limit_bytes: blob.limit_bytes,
                read_only: true,
                ..FileContent::default()
            })
        })
    }

    fn write(&self, _: String, _: String, _: &mut App) -> Writing {
        Task::ready(Err(CallError::Encode("a revision is read only".into())))
    }
}

/// A file from outside every imported repository.
pub struct LocalFileIo {
    pub path: String,
}

impl FileIo for LocalFileIo {
    fn read(&self, cx: &mut App) -> Reading {
        let args = OpenedFilesReadArgs {
            path: self.path.clone(),
        };
        let call = client::call(bridge::OPENED_FILES_SERVICE_READ, (args,), cx);
        cx.background_spawn(call.wait())
    }

    fn write(&self, text: String, base_hash: String, cx: &mut App) -> Writing {
        let args = OpenedFilesWriteArgs {
            path: self.path.clone(),
            text,
            base_hash,
        };
        let call = client::call(bridge::OPENED_FILES_SERVICE_WRITE, (args,), cx);
        cx.background_spawn(async move { call.wait().await.map(|written| written.hash) })
    }
}

/// A viewer read as an edit read: `found` carries the hash a save must present, and text that is
/// not valid UTF-8, or a `.git` pointer file, never edits.
pub fn edit_content(c: FileContent) -> EditContent {
    let refused = match c.kind.as_str() {
        "found" if c.read_only => Some("readOnly"),
        "found" if c.not_utf8 => Some("notUtf8"),
        "found" => None,
        kind => Some(kind),
    };
    match refused {
        Some(kind) => EditContent {
            kind: kind.to_owned(),
            text: String::new(),
            hash: String::new(),
            language: c.language,
        },
        None => EditContent {
            kind: c.kind,
            hash: c.stat.map(|stat| stat.hash).unwrap_or_default(),
            text: c.text,
            language: c.language,
        },
    }
}
