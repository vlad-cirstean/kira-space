//! Open repositories and what is checked before an operation. Git's arguments and parsers are
//! `kira-git-porcelain`'s, running it is `kira-svc-gitclient`'s.

#![forbid(unsafe_code)]

mod auto_fetch;
mod base;
mod cache;
mod checks;
mod conn;
mod entry;
mod error;
mod extension;
mod facts;
mod git;
mod meta;
mod oplog;
mod ops;
pub mod preflight;
mod reads;
mod refs;
mod registry;
mod remote;
mod run_git;
mod search;
mod settings;
mod stash;
pub mod state_files;
mod status;
mod subscriber;
mod walk;
mod worktree;
mod worktree_state;

pub use base::{cat_error, find_branch_ref};
pub use conn::{Conn, ConnEvent, Emit};
pub use entry::{RepoEntry, Subscription};
pub use error::GitError;
pub use extension::{Attached, EntryExtension};
pub use ops::{OpExtras, TRASH_KEEP_MARKER, remove_blocked};
pub use reads::{MAX_PATCH_BYTES, PatchBody};
pub use registry::{Deps, Hold, LINGER, Registry};
pub use remote::RemoteClient;
pub use run_git::GitRunKind;
pub use search::{Found, Limits};
pub use settings::{AppGit, GitSettings, RepoGit};
pub use subscriber::ChangeKind;
pub use walk::{ChunkSink, StreamChunk, Walk};
pub use worktree::{NewWorktree, dirty_token};
