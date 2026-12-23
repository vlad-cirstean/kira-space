//! What a row's Review code control offers.

use kira_wire::adewire::Branch;

use super::graph::{BranchGraph, is_draft};
use super::rebase::base_name;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewTip {
    CreateFirst,
    BaseMissing { base: String },
    Nothing { base: String, branch: String },
    Uncommitted { count: usize },
    Mixed { count: usize },
    Review,
}

/// Whether it is disabled, and why it says what it says; `None` for a parked branch.
pub fn review_choice(
    branch: &Branch,
    graph: &BranchGraph,
    main_name: &str,
) -> Option<(bool, ReviewTip)> {
    if branch.kind == "parked" {
        return None;
    }
    if is_draft(branch) {
        return Some((true, ReviewTip::CreateFirst));
    }
    if branch.base_missing {
        let base = branch.base.clone();
        return Some((true, ReviewTip::BaseMissing { base }));
    }
    let dirty = branch.dirty.len();
    Some(match (branch.ahead, dirty) {
        (0, 0) => (
            true,
            ReviewTip::Nothing {
                base: base_name(branch, graph, main_name),
                branch: branch.name.clone(),
            },
        ),
        (0, count) => (false, ReviewTip::Uncommitted { count }),
        (_, 0) => (false, ReviewTip::Review),
        (_, count) => (false, ReviewTip::Mixed { count }),
    })
}
