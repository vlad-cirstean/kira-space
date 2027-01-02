//! The kind of a failed write, read from what git printed. The order of the rules is the meaning:
//! a narrow one stands before the broad one that would take its text.

/// Case-folded text, and the kind when one of its groups matches whole.
type Rule = (&'static str, &'static [&'static [&'static str]]);

/// Anchored at the line start: a commit subject like "Handle connection refused" must not read as
/// a network failure.
fn has_conflict_line(lower: &str) -> bool {
    lower.lines().map(str::trim).any(|line| {
        [
            "error: could not apply ",
            "error: could not revert ",
            "conflict (",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
    })
}

const RULES: &[Rule] = &[
    ("HookRejected", &[&["hook declined"]]),
    ("LeaseViolation", &[&["(stale info)"]]),
    (
        "RemoteRefUpdated",
        &[&["(remote ref updated since checkout)"]],
    ),
    (
        "NonFastForward",
        &[
            &["! [rejected]"],
            &["non-fast-forward"],
            &["fetch first"],
            // `merge --ff-only` on a diverged branch.
            &["not possible to fast-forward"],
        ],
    ),
    (
        "AuthFailed",
        &[
            &["terminal prompts disabled"],
            &["could not read username"],
            &["could not read password"],
            &["authentication failed for"],
            &["unable to read askpass response"],
        ],
    ),
    (
        "NetworkFailed",
        &[
            &["could not resolve host"],
            &["connection refused"],
            &["connection timed out"],
            &["unable to access '"],
        ],
    ),
    (
        "RemoteNotFound",
        &[
            &["does not appear to be a git repository"],
            &["repository not found"],
        ],
    ),
    (
        "RemoteRefMissing",
        &[&["remote ref does not exist"], &["unable to delete '"]],
    ),
    ("AlreadyExists", &[&["already exists"]]),
    ("NotFullyMerged", &[&["is not fully merged"]]),
    ("WorktreeConflict", &[&["used by worktree at"]]),
    ("StashIndexConflict", &[&["conflicts in index"]]),
    (
        "UntrackedWouldBeOverwritten",
        &[&["untracked working tree file"]],
    ),
    (
        "DirtyWorktree",
        &[
            &["local changes to the following files would be overwritten"],
            &["cannot rebase: you have unstaged changes"],
            &["cannot rebase: your index contains uncommitted changes"],
            &["contains modified or untracked files"],
        ],
    ),
    // Not `LockHeld`: that one means retry, this one means unlock the worktree.
    ("WorktreeLocked", &[&["locked working tree"]]),
    (
        "OperationInProgress",
        &[
            &["cannot switch branch while"],
            &["there is no", "in progress"],
        ],
    ),
    (
        "Conflict",
        &[&["could not apply"], &["could not revert"], &["conflict ("]],
    ),
    (
        "NotFound",
        &[
            &["reference is not a tree:"],
            &["no branch named"],
            &["not found"],
            &["bad object"],
            &["invalid reference"],
            &["no such branch/commit"],
        ],
    ),
    (
        "LockHeld",
        &[
            &["index.lock"],
            &["another git process seems to be running"],
        ],
    ),
];

/// The kind of `stderr`, `Unknown` when no rule knows it. Lines git indents with a tab list paths,
/// which could hold any of the texts.
pub fn classify_op_error(stderr: &str) -> &'static str {
    let lower = stderr
        .split('\n')
        .filter(|line| !line.starts_with('\t'))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    if has_conflict_line(&lower) {
        return "Conflict";
    }
    RULES
        .iter()
        .find(|(_, groups)| {
            groups
                .iter()
                .any(|group| group.iter().all(|text| lower.contains(text)))
        })
        .map_or("Unknown", |(kind, _)| kind)
}

/// The porcelain line's reason (empty for a fetch) first, then [`classify_op_error`].
pub fn classify_remote_error(porcelain_reason: &str, stderr: &str) -> &'static str {
    let lower = porcelain_reason.to_lowercase();
    if lower.contains("hook declined") {
        "HookRejected"
    } else if lower.contains("stale info") {
        "LeaseViolation"
    } else if lower.contains("remote ref updated since checkout") {
        "RemoteRefUpdated"
    } else if lower.contains("fetch first") || lower.contains("non-fast-forward") {
        "NonFastForward"
    } else {
        classify_op_error(stderr)
    }
}

/// What the other side said: every `remote: ` line, without its prefix.
pub fn remote_message(stderr: &str) -> String {
    stderr
        .split('\n')
        .filter_map(|line| line.strip_prefix("remote: "))
        .map(|line| line.trim_end_matches(' '))
        .collect::<Vec<_>>()
        .join("\n")
}
