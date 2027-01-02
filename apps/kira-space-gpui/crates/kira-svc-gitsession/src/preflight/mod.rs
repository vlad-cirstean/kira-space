//! The checks before an operation, as pure functions: facts in, wire answer out.

mod checkout;
mod operation;
mod pull;
mod push;
mod stash;
mod status;
mod worktree;

pub use checkout::{CheckoutInput, classify_checkout, strip_remote_prefix};
pub use operation::{StateFiles, classify_in_progress, describe_in_progress};
pub use pull::{
    PullConfig, PullInput, classify_pull, map_rebase_value, resolve_pull_strategy,
    resolve_rebase_merges,
};
pub use push::{PushInput, classify_push, match_protected_branch};
pub use stash::{StashBranchInput, classify_stash_branch};
pub use status::{
    DIRTY_PATHS_DISPLAY_CAP, DirtyPath, dirty_paths, head_state, summarize_status, unmerged_paths,
};
pub use worktree::{
    WorktreeAddInput, WorktreeRemoveInput, classify_worktree_add, classify_worktree_remove,
};
