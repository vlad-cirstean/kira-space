//! Open repositories and what is checked before an operation. Git's arguments and parsers are
//! `kira-git-porcelain`'s, running it is `kira-svc-gitclient`'s.

#![forbid(unsafe_code)]

mod entry;
mod error;
mod extension;
pub mod preflight;
mod registry;
pub mod state_files;
mod subscriber;

pub use entry::{RepoEntry, Subscription};
pub use error::GitError;
pub use extension::{Attached, EntryExtension};
pub use registry::{Deps, Hold, LINGER, Registry};
pub use subscriber::ChangeKind;
