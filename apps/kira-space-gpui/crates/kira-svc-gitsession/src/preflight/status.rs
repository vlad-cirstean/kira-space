use kira_git_porcelain::path::wire_text;
use kira_git_porcelain::status::{BranchInfo, EntryKind, StatusResult};
use kira_wire::gitpreflight::{
    HeadState, InProgressOperation, StatusCounts, StatusSummary, StatusUpstream,
};

/// How many dirty paths a summary shows. The checks use them all.
pub const DIRTY_PATHS_DISPLAY_CAP: usize = 200;

/// One path that is not clean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirtyPath {
    pub path: String,
    pub tracked: bool,
}

pub fn head_state(branch: &BranchInfo) -> HeadState {
    let (kind, name, sha) = if branch.detached {
        ("detached", String::new(), branch.oid.clone())
    } else if branch.unborn {
        ("unborn", branch.head_name.clone(), String::new())
    } else {
        ("branch", branch.head_name.clone(), String::new())
    };
    HeadState {
        kind: kind.to_owned(),
        name,
        sha,
    }
}

/// `dirty_paths` is whole; the caller caps what it shows.
pub fn summarize_status(
    result: &StatusResult,
    in_progress: Option<InProgressOperation>,
) -> StatusSummary {
    let mut counts = StatusCounts::default();
    let mut paths = Vec::new();
    for entry in &result.entries {
        match entry.kind {
            EntryKind::Ordinary | EntryKind::Renamed => {
                counts.staged += i64::from(entry.staged != b'.');
                counts.unstaged += i64::from(entry.unstaged != b'.');
            }
            EntryKind::Unmerged => counts.unmerged += 1,
            EntryKind::Untracked => counts.untracked += 1,
            EntryKind::Ignored => continue,
        }
        paths.push(wire_text(&entry.path));
    }
    let upstream = result.branch.upstream.as_ref().map(|name| {
        let (ahead, behind) = result.branch.ahead_behind.unwrap_or_default();
        StatusUpstream {
            name: name.clone(),
            ahead,
            behind,
        }
    });
    StatusSummary {
        head: head_state(&result.branch),
        upstream,
        is_clean: counts == StatusCounts::default(),
        counts,
        dirty_paths: paths,
        dirty_truncated: false,
        in_progress,
        auto_fetch: None,
    }
}

pub fn dirty_paths(result: &StatusResult) -> Vec<DirtyPath> {
    let mut out = Vec::with_capacity(result.entries.len());
    let mut push = |path: &[u8], tracked| {
        out.push(DirtyPath {
            path: wire_text(path),
            tracked,
        });
    };
    for entry in &result.entries {
        match entry.kind {
            EntryKind::Ordinary | EntryKind::Unmerged => push(&entry.path, true),
            EntryKind::Renamed => {
                push(&entry.path, true);
                // Git refuses a checkout that rewrites a rename's source.
                if !entry.original_path.is_empty() {
                    push(&entry.original_path, true);
                }
            }
            EntryKind::Untracked => push(&entry.path, false),
            EntryKind::Ignored => {}
        }
    }
    out
}

pub fn unmerged_paths(result: &StatusResult) -> Vec<String> {
    result
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Unmerged)
        .map(|entry| wire_text(&entry.path))
        .collect()
}
