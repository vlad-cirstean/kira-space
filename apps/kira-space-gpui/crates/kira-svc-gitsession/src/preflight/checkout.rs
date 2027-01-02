use std::collections::HashSet;

use kira_wire::gitpreflight::{
    CheckoutBlocker, CheckoutPreflight, CheckoutTarget, CreatesTracking, InProgressOperation,
};

use super::DirtyPath;

pub struct CheckoutInput {
    /// `kind` is `branch`, `remoteBranch`, `tag` or `sha`.
    pub target: CheckoutTarget,
    /// The request's choice, `switch` or `detach`.
    pub mode: String,
    pub dirty: Vec<DirtyPath>,
    /// The paths the checkout would rewrite.
    pub rewritten: Vec<String>,
    pub in_progress: Option<InProgressOperation>,
    /// The other linked worktree that has the target ref checked out.
    pub checked_out_in: Option<String>,
    /// Whether the caller can stash, which enables `stashAndCarry` and `autoStash`.
    pub stash_available: bool,
}

/// A set intersection, not a merge simulation: git refuses even an identical local edit.
pub fn classify_checkout(input: CheckoutInput) -> CheckoutPreflight {
    let rewritten: HashSet<&str> = input.rewritten.iter().map(String::as_str).collect();
    let (mut tracked, mut untracked, mut carried) = (Vec::new(), Vec::new(), Vec::new());
    for dirty in &input.dirty {
        let bucket = match (rewritten.contains(dirty.path.as_str()), dirty.tracked) {
            (true, true) => &mut tracked,
            (true, false) => &mut untracked,
            (false, _) => &mut carried,
        };
        bucket.push(dirty.path.clone());
    }

    let mut blockers = Vec::new();
    let blocker = |kind: &str| CheckoutBlocker {
        kind: kind.to_owned(),
        ..CheckoutBlocker::default()
    };
    if let Some(operation) = &input.in_progress {
        blockers.push(CheckoutBlocker {
            operation: Some(operation.clone()),
            ..blocker("inProgressOperation")
        });
    }
    if let Some(path) = &input.checked_out_in {
        blockers.push(CheckoutBlocker {
            branch: input.target.name.clone(),
            worktree_path: path.clone(),
            ..blocker("worktreeConflict")
        });
    }
    let (has_tracked, has_untracked) = (!tracked.is_empty(), !untracked.is_empty());
    if has_untracked {
        blockers.push(CheckoutBlocker {
            paths: untracked,
            ..blocker("blockedByUntracked")
        });
    }
    if has_tracked {
        blockers.push(CheckoutBlocker {
            paths: tracked,
            ..blocker("blockedByTracked")
        });
    }

    let verdict = if !blockers.is_empty() {
        "blocked"
    } else if !carried.is_empty() {
        "cleanCarry"
    } else {
        "clean"
    };

    let idle = input.in_progress.is_none();
    let mut routes: Vec<String> = Vec::new();
    // Discard cannot clear an untracked block.
    if has_tracked && !has_untracked {
        routes.push("discard".into());
        if input.stash_available {
            routes.push("stashAndCarry".into());
        }
    }
    // The only route that also clears an untracked block. Withheld mid-operation, where
    // `stash push` fails without a word.
    if input.stash_available && idle && (has_tracked || has_untracked) {
        routes.push("autoStash".into());
    }
    let switching = input.mode == "switch";
    let kind = input.target.kind.as_str();
    // `switch --detach` succeeds where a plain switch exits 128.
    if input.checked_out_in.is_some()
        && idle
        && switching
        && matches!(kind, "branch" | "remoteBranch")
    {
        routes.push("detachHere".into());
    }

    let detaches = input.mode == "detach" || matches!(kind, "tag" | "sha");
    let creates_tracking = (switching && kind == "remoteBranch").then(|| CreatesTracking {
        branch: strip_remote_prefix(&input.target.name).to_owned(),
        upstream: input.target.name.clone(),
    });

    CheckoutPreflight {
        target: input.target,
        detaches,
        creates_tracking,
        carried,
        blockers,
        verdict: verdict.to_owned(),
        routes,
    }
}

/// `origin/topic` is `topic`; a remote name with a slash defeats this.
pub fn strip_remote_prefix(name: &str) -> &str {
    name.split_once('/').map_or(name, |(_, branch)| branch)
}
