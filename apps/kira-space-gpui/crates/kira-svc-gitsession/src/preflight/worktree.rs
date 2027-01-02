use kira_wire::gitpreflight::{
    WorktreeAddBlocker, WorktreeAddNote, WorktreeAddPreflight, WorktreeRemoveBlocker,
    WorktreeRemovePreflight,
};

pub struct WorktreeAddInput {
    pub path: String,
    /// `existingBranch`, `newBranch` or `detach`.
    pub mode: String,
    pub branch: String,
    pub start_point: String,
    /// Git refuses an existing path.
    pub path_exists: bool,
    pub path_inside_repo: bool,
    pub path_inside_git_dir: bool,
    /// Git creates the parent, so this is only a note.
    pub parent_missing: bool,
    pub checked_out_elsewhere: Option<String>,
    pub branch_exists: bool,
    pub start_point_resolves: bool,
}

/// Every blocker that applies, in order.
pub fn classify_worktree_add(input: WorktreeAddInput) -> WorktreeAddPreflight {
    let blocker = |kind: &str| WorktreeAddBlocker {
        kind: kind.to_owned(),
        ..WorktreeAddBlocker::default()
    };
    let at_path = |kind: &str| WorktreeAddBlocker {
        path: input.path.clone(),
        ..blocker(kind)
    };
    let on_branch = |kind: &str| WorktreeAddBlocker {
        branch: input.branch.clone(),
        ..blocker(kind)
    };
    let existing = input.mode == "existingBranch";

    let mut blockers = Vec::new();
    if input.path.is_empty() || input.path_inside_git_dir {
        blockers.push(at_path("invalidPath"));
    }
    if input.path_exists {
        blockers.push(at_path("pathExists"));
    }
    if existing && let Some(other) = &input.checked_out_elsewhere {
        blockers.push(WorktreeAddBlocker {
            worktree_path: other.clone(),
            ..on_branch("branchCheckedOutElsewhere")
        });
    }
    if input.mode == "newBranch" && input.branch_exists {
        blockers.push(on_branch("branchExists"));
    }
    if !input.start_point_resolves {
        let start_point = if existing {
            &input.branch
        } else {
            &input.start_point
        };
        blockers.push(WorktreeAddBlocker {
            start_point: start_point.clone(),
            ..blocker("unknownStartPoint")
        });
    }

    let notes = [
        (input.path_inside_repo, "pathInsideRepo"),
        (input.parent_missing, "parentDirectoryMissing"),
        (input.mode == "detach", "detachedHead"),
    ]
    .into_iter()
    .filter(|(applies, _)| *applies)
    .map(|(_, kind)| WorktreeAddNote {
        kind: kind.to_owned(),
        path: input.path.clone(),
    })
    .collect();

    // Detaching cures only a branch in use elsewhere.
    let routes = match blockers.as_slice() {
        [only] if only.kind == "branchCheckedOutElsewhere" => vec!["detachHere".to_owned()],
        _ => Vec::new(),
    };
    let verdict = if blockers.is_empty() {
        "clean"
    } else {
        "blocked"
    };
    WorktreeAddPreflight {
        path: input.path,
        mode: input.mode,
        branch: input.branch,
        blockers,
        notes,
        verdict: verdict.to_owned(),
        routes,
    }
}

#[derive(Default)]
pub struct WorktreeRemoveInput {
    pub path: String,
    /// The path matches a listed worktree exactly: nothing destructive runs on another path.
    pub is_worktree: bool,
    pub is_main: bool,
    /// This repository's own root.
    pub is_current: bool,
    pub open_elsewhere: bool,
    pub locked_reason: Option<String>,
    /// Empty when clean.
    pub dirty_token: String,
}

/// A blocker stands before the uncommitted changes.
pub fn classify_worktree_remove(input: WorktreeRemoveInput) -> WorktreeRemovePreflight {
    let blocker = |kind: &str| WorktreeRemoveBlocker {
        kind: kind.to_owned(),
        ..WorktreeRemoveBlocker::default()
    };
    let mut blockers = Vec::new();
    if !input.is_worktree {
        blockers.push(WorktreeRemoveBlocker {
            path: input.path.clone(),
            ..blocker("notAWorktree")
        });
    }
    if input.is_main {
        blockers.push(blocker("mainWorktree"));
    }
    if input.is_current {
        blockers.push(blocker("currentWorktree"));
    }
    if input.open_elsewhere {
        blockers.push(blocker("openInAnotherWindow"));
    }
    if let Some(reason) = input.locked_reason {
        blockers.push(WorktreeRemoveBlocker {
            reason,
            ..blocker("locked")
        });
    }

    let dirty = blockers.is_empty() && !input.dirty_token.is_empty();
    let verdict = match (blockers.is_empty(), dirty) {
        (false, _) => "blocked",
        (true, true) => "dirty",
        (true, false) => "clean",
    };
    WorktreeRemovePreflight {
        path: input.path,
        blockers,
        requires_typed_confirmation: dirty,
        confirm_token: if dirty {
            input.dirty_token
        } else {
            String::new()
        },
        routes: if dirty {
            vec!["force".to_owned()]
        } else {
            Vec::new()
        },
        verdict: verdict.to_owned(),
    }
}
