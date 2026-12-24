//! How worktrees are named and ordered in lists.

use kira_core::text::short_sha;
use kira_i18n::collate::natural_cmp;
use kira_wire::gitsession::WorktreeEntry;

/// The current worktree first, then the main one, then the rest, each by path.
pub fn order_worktrees(entries: &mut [WorktreeEntry]) {
    let rank = |e: &WorktreeEntry| match (e.is_current, e.is_main) {
        (true, _) => 0,
        (false, true) => 1,
        _ => 2,
    };
    entries.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| natural_cmp(&a.path, &b.path))
    });
}

pub fn worktree_label(entry: &WorktreeEntry) -> String {
    if let Some(branch) = &entry.branch {
        return branch
            .strip_prefix("refs/heads/")
            .unwrap_or(branch)
            .to_owned();
    }
    match &entry.head {
        Some(head) if entry.is_detached => {
            format!("detached @ {}", short_sha(head))
        }
        _ if entry.is_bare => "bare".to_owned(),
        _ => "unknown".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_then_main_then_paths_in_number_order() {
        let entry = |path: &str, is_current, is_main| WorktreeEntry {
            path: path.into(),
            is_current,
            is_main,
            ..WorktreeEntry::default()
        };
        let mut entries = [
            entry("/w10", false, false),
            entry("/w2", false, false),
            entry("/main", false, true),
            entry("/here", true, false),
        ];
        order_worktrees(&mut entries);
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["/here", "/main", "/w2", "/w10"]);
    }
}
