//! The state files of a worktree's git folder.

use std::path::Path;

use kira_files::Service;
use kira_wire::gitpreflight::InProgressKind;

use crate::preflight::StateFiles;

/// Reads `git_dir`, never the common dir. It blocks.
pub fn read_state_files(git_dir: &Path) -> StateFiles {
    let files = Service::host();
    let read = |name: &str| {
        let (bytes, _) = files.read(&git_dir.join(name), 0).ok()?;
        let text = String::from_utf8_lossy(&bytes).trim().to_owned();
        (!text.is_empty()).then_some(text)
    };
    let exists = |name: &str| files.stat(&git_dir.join(name)).is_ok();
    // The merge backend writes `rebase-merge/`, the apply backend and `git am` `rebase-apply/`.
    let rebase = |name: &str| {
        read(&format!("rebase-merge/{name}")).or_else(|| read(&format!("rebase-apply/{name}")))
    };
    let todo = read("sequencer/todo").and_then(|todo| {
        let command = todo
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))?;
        match command.split(' ').next() {
            Some("revert") => Some(InProgressKind::REVERT),
            Some("pick") => Some(InProgressKind::CHERRY_PICK),
            _ => None,
        }
    });
    StateFiles {
        merge_head: read("MERGE_HEAD"),
        cherry_pick_head: read("CHERRY_PICK_HEAD"),
        revert_head: read("REVERT_HEAD"),
        bisect_log: exists("BISECT_LOG"),
        rebase_merge_dir: exists("rebase-merge"),
        rebase_apply_dir: exists("rebase-apply"),
        rebase_apply_applying: exists("rebase-apply/applying"),
        rebase_head_name: rebase("head-name"),
        rebase_onto: rebase("onto"),
        sequencer_dir: exists("sequencer"),
        sequencer_todo: todo,
    }
}
