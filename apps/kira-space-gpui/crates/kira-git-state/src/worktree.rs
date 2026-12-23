//! How a worktree is named in lists.

use kira_wire::gitsession::WorktreeEntry;

pub fn worktree_label(entry: &WorktreeEntry) -> String {
    if let Some(branch) = &entry.branch {
        return branch
            .strip_prefix("refs/heads/")
            .unwrap_or(branch)
            .to_owned();
    }
    match &entry.head {
        Some(head) if entry.is_detached => {
            format!("detached @ {}", head.chars().take(7).collect::<String>())
        }
        _ if entry.is_bare => "bare".to_owned(),
        _ => "unknown".to_owned(),
    }
}
