//! What a half-done git operation allows, and how it is named.

use kira_core::text::short_sha;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::git;
use kira_wire::gitpreflight::InProgressOperation;

/// Operations that move HEAD or the work tree wait for the half-done one to end.
pub fn can_run_op(in_progress: Option<&InProgressOperation>, kind: &str) -> bool {
    in_progress.is_none() || !matches!(kind, "checkout" | "stashPop" | "stashApply" | "stashBranch")
}

/// The label of a half-done operation and the parameter it takes.
pub fn describe_in_progress(op: &InProgressOperation) -> (Message, Option<(&'static str, String)>) {
    let sha = op
        .other_sha
        .as_deref()
        .filter(|sha| !sha.is_empty())
        .map(|sha| ("sha", short_sha(sha).to_owned()));
    let by_sha = |with: Message, without: Message| match sha.clone() {
        Some(sha) => (with, Some(sha)),
        None => (without, None),
    };
    match &*op.kind.0 {
        "rebase" => {
            let branch = op
                .head_name
                .as_deref()
                .map(|name| name.strip_prefix("refs/heads/").unwrap_or(name))
                .filter(|name| !name.is_empty());
            match branch {
                Some(branch) => (
                    git::OP_IN_PROGRESS_REBASE_WITH_BRANCH_LABEL,
                    Some(("branch", branch.to_owned())),
                ),
                None => (git::OP_IN_PROGRESS_REBASE_LABEL, None),
            }
        }
        "bisect" => (git::OP_IN_PROGRESS_BISECT_LABEL, None),
        "merge" => by_sha(
            git::OP_IN_PROGRESS_MERGE_WITH_SHA_LABEL,
            git::OP_IN_PROGRESS_MERGE_LABEL,
        ),
        "cherryPick" => by_sha(
            git::OP_IN_PROGRESS_CHERRY_PICK_WITH_SHA_LABEL,
            git::OP_IN_PROGRESS_CHERRY_PICK_LABEL,
        ),
        "revert" => by_sha(
            git::OP_IN_PROGRESS_REVERT_WITH_SHA_LABEL,
            git::OP_IN_PROGRESS_REVERT_LABEL,
        ),
        _ => (git::OP_IN_PROGRESS_UNMERGED_ONLY_LABEL, None),
    }
}

#[cfg(test)]
mod tests {
    use kira_wire::gitpreflight::InProgressKind;

    use super::*;

    #[test]
    fn a_half_done_operation_gates_moves_and_is_named() {
        let op = |kind: InProgressKind| InProgressOperation {
            kind,
            other_sha: Some("0123456789".into()),
            head_name: Some("refs/heads/topic".into()),
            ..InProgressOperation::default()
        };
        let merge = op(InProgressKind::MERGE);
        assert!(!can_run_op(Some(&merge), "checkout"));
        assert!(!can_run_op(Some(&merge), "stashPop"));
        assert!(can_run_op(Some(&merge), "branchDelete"));
        assert!(can_run_op(None, "checkout"));
        assert_eq!(
            describe_in_progress(&merge),
            (
                git::OP_IN_PROGRESS_MERGE_WITH_SHA_LABEL,
                Some(("sha", "0123456".into()))
            )
        );
        assert_eq!(
            describe_in_progress(&op(InProgressKind::REBASE)).1,
            Some(("branch", "topic".into()))
        );
    }
}
