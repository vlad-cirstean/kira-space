//! What a row's Review code control offers.

use kira_wire::adewire::Branch;

use super::graph::is_draft;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewTip {
    CreateFirst,
    BaseMissing,
    Nothing,
    Uncommitted { count: usize },
    Mixed { count: usize },
    Review,
}

/// Whether it is disabled, and why it says what it says; `None` for a parked branch.
pub fn review_choice(branch: &Branch) -> Option<(bool, ReviewTip)> {
    if branch.kind == "parked" {
        return None;
    }
    if is_draft(branch) {
        return Some((true, ReviewTip::CreateFirst));
    }
    if branch.base_missing {
        return Some((true, ReviewTip::BaseMissing));
    }
    let dirty = branch.dirty.len();
    Some(match (branch.ahead, dirty) {
        (0, 0) => (true, ReviewTip::Nothing),
        (0, count) => (false, ReviewTip::Uncommitted { count }),
        (_, 0) => (false, ReviewTip::Review),
        (_, count) => (false, ReviewTip::Mixed { count }),
    })
}
