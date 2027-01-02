//! What the task files pane lists: one folder from disk, and git's status of the tree.

use std::collections::BTreeMap;
use std::path::Path;

use kira_files::{Kind, Service as Files};
use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::records::RecordSplitter;
use kira_git_porcelain::status::{EntryKind, StatusEntry, parse_status, status_args};
use kira_service::{ServiceError, codes};
use kira_svc_gitclient::{Call, Spec, checked};
use kira_wire::codeworkspace::FileEntry;

use crate::sessions::Session;

/// The cap of one answer.
const MAX_LISTED: usize = 200_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DirListing {
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
}

/// The entries of `dir`, empty for the root, by name. A link is a file entry, never entered. A
/// folder that is gone lists empty.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn list_dir(files: &Files, dir: &str) -> Result<DirListing, ServiceError> {
    let name = if dir.is_empty() { "." } else { dir };
    let entries = match files.read_dir(Path::new(name)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == Kind::NotFound && !dir.is_empty() => {
            return Ok(DirListing::default());
        }
        Err(error) => {
            let why = format!("codeworkspace: list {dir:?}: {error}");
            return Err(ServiceError::new(codes::INTERNAL, why));
        }
    };
    Ok(DirListing {
        truncated: entries.len() > MAX_LISTED,
        entries: entries
            .into_iter()
            .take(MAX_LISTED)
            .map(|entry| FileEntry {
                name: entry.name.to_string_lossy().into_owned(),
                dir: entry.info.is_dir(),
            })
            .collect(),
    })
}

/// A and D win over M, staged or not.
fn glyph(entry: &StatusEntry) -> &'static str {
    match entry.kind {
        EntryKind::Untracked => "?",
        // A conflict has no glyph here; M is nearest: content differs from HEAD.
        EntryKind::Unmerged => "M",
        _ => [entry.staged, entry.unstaged]
            .into_iter()
            .find_map(|code| match code {
                b'A' => Some("A"),
                b'D' => Some("D"),
                _ => None,
            })
            .unwrap_or("M"),
    }
}

/// `git status` as path to glyph; an untracked folder is listed without git's trailing slash.
///
/// # Errors
///
/// When git fails or prints what is no status.
pub async fn status(
    call: &Call,
    session: &Session,
) -> Result<BTreeMap<String, String>, ServiceError> {
    let args = status_args();
    let spec = Spec {
        dir: Some(session.root().to_path_buf()),
        args: args.clone(),
        read_only: true,
        ..Spec::default()
    };
    let ran = session.runner().run(call, session.git(), spec).await;
    let output = checked(call, &args, ran)
        .map_err(|error| ServiceError::new(codes::INTERNAL, format!("git status: {error}")))?;
    let failed = |what: &str, why: String| {
        ServiceError::new(codes::INTERNAL, format!("{what} status: {why}"))
    };
    let mut splitter = RecordSplitter::new(0);
    let records = splitter
        .push(&output.stdout)
        .map_err(|error| failed("split", error.to_string()))?;
    if splitter.flush().is_some() {
        return Err(failed("split", "unterminated trailing bytes".into()));
    }
    let result = parse_status(&records).map_err(|error| failed("parse", error.to_string()))?;
    Ok(result
        .entries
        .iter()
        .map(|entry| {
            let path = wire_text(&entry.path);
            let path = match entry.kind {
                EntryKind::Untracked => path.strip_suffix('/').unwrap_or(&path),
                _ => &path,
            };
            (path.to_owned(), glyph(entry).to_owned())
        })
        .collect())
}
