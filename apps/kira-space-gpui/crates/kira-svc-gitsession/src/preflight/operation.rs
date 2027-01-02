use kira_svc_gitclient::short_sha;
use kira_wire::gitpreflight::{InProgressKind, InProgressOperation};

/// What a worktree's own git folder says. A missing file is the default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateFiles {
    pub merge_head: Option<String>,
    pub cherry_pick_head: Option<String>,
    pub revert_head: Option<String>,
    pub bisect_log: bool,
    pub rebase_merge_dir: bool,
    pub rebase_apply_dir: bool,
    /// `rebase-apply/applying`: a plain `git am`, not a rebase.
    pub rebase_apply_applying: bool,
    pub rebase_head_name: Option<String>,
    pub rebase_onto: Option<String>,
    pub sequencer_dir: bool,
    /// The first command of `sequencer/todo`, for a sequence with no `*_HEAD` left.
    pub sequencer_todo: Option<InProgressKind>,
}

/// Rebase first, as a conflicted rebase leaves sequencer files; then merge, cherry pick, revert,
/// the sequencer, bisect and bare unmerged paths. `AUTO_MERGE` lingers after an aborted cherry
/// pick, so it is no input.
pub fn classify_in_progress(
    files: &StateFiles,
    unmerged: Vec<String>,
) -> Option<InProgressOperation> {
    let of = |kind: InProgressKind, can_continue: bool, can_abort: bool, unmerged: Vec<String>| {
        let can_skip = [
            InProgressKind::CHERRY_PICK,
            InProgressKind::REVERT,
            InProgressKind::REBASE,
        ]
        .contains(&kind);
        InProgressOperation {
            kind,
            other_sha: None,
            head_name: None,
            unmerged_count: i64::try_from(unmerged.len()).unwrap_or(i64::MAX),
            conflicted_paths: unmerged,
            can_continue,
            can_abort,
            is_sequence: files.sequencer_dir,
            can_skip,
        }
    };

    if files.rebase_merge_dir || files.rebase_apply_dir {
        // A `git am` is only reported, under the rebase kind that the wire has.
        let am = files.rebase_apply_dir && files.rebase_apply_applying;
        let mut operation = of(InProgressKind::REBASE, !am, !am, unmerged);
        operation.can_skip = !am;
        operation.other_sha.clone_from(&files.rebase_onto);
        operation.head_name.clone_from(&files.rebase_head_name);
        return Some(operation);
    }
    let heads = [
        (InProgressKind::MERGE, &files.merge_head),
        (InProgressKind::CHERRY_PICK, &files.cherry_pick_head),
        (InProgressKind::REVERT, &files.revert_head),
    ];
    for (kind, head) in heads {
        if head.is_some() {
            let mut operation = of(kind, true, true, unmerged);
            operation.other_sha.clone_from(head);
            return Some(operation);
        }
    }
    if files.sequencer_dir
        && let Some(kind) = &files.sequencer_todo
    {
        return Some(of(kind.clone(), true, true, unmerged));
    }
    if files.bisect_log {
        return Some(of(InProgressKind::BISECT, false, true, unmerged));
    }
    if !unmerged.is_empty() {
        return Some(of(InProgressKind::UNMERGED_ONLY, false, false, unmerged));
    }
    None
}

/// The operation in the user's terms, as the banner and a gated control's tooltip name it.
pub fn describe_in_progress(operation: &InProgressOperation) -> String {
    let kind = &operation.kind;
    if *kind == InProgressKind::REBASE {
        let head = operation.head_name.as_deref().unwrap_or_default();
        let branch = head.strip_prefix("refs/heads/").unwrap_or(head);
        return match branch.is_empty() {
            true => "Rebasing".to_owned(),
            false => format!("Rebasing {branch}"),
        };
    }
    if *kind == InProgressKind::UNMERGED_ONLY {
        return "Unresolved conflict".to_owned();
    }
    let label = [
        (InProgressKind::MERGE, "Merging"),
        (InProgressKind::CHERRY_PICK, "Cherry-picking"),
        (InProgressKind::REVERT, "Reverting"),
        (InProgressKind::BISECT, "Bisecting"),
    ]
    .into_iter()
    .find_map(|(of, label)| (*kind == of).then_some(label))
    .unwrap_or_default();
    match operation.other_sha.as_deref() {
        Some(sha) if !sha.is_empty() => format!("{label} `{}`", short_sha(sha)),
        _ => label.to_owned(),
    }
}
