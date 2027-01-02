use kira_wire::gitpreflight::{CheckoutPreflight, StashBranchName, StashBranchPreflight};

pub struct StashBranchInput {
    pub name: String,
    /// A branch of that name exists.
    pub exists: bool,
    pub checkout: CheckoutPreflight,
}

fn name_error(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("Name cannot be empty.")
    } else if name.starts_with('-') {
        Some("Name cannot start with '-'.")
    } else if name.contains("@{") {
        Some("Name cannot contain '@{' (reserved by git's reflog shorthand).")
    } else {
        None
    }
}

/// `stash branch` creates the branch at the stash's base, so only creating it can fail.
pub fn classify_stash_branch(input: StashBranchInput) -> StashBranchPreflight {
    let invalid = name_error(&input.name);
    let error = invalid.or(input
        .exists
        .then_some("A branch with this name already exists."));
    let verdict = match error {
        Some(_) => "invalidName",
        None if !input.checkout.blockers.is_empty() => "blocked",
        None => "clean",
    };
    StashBranchPreflight {
        name: StashBranchName {
            valid: invalid.is_none(),
            error: error.map(str::to_owned),
            exists: input.exists,
        },
        checkout: input.checkout,
        verdict: verdict.to_owned(),
    }
}
