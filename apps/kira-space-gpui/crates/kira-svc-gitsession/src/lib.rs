//! Open repositories: what is checked before an operation runs. Git's arguments and parsers are
//! `kira-git-porcelain`'s, running it is `kira-svc-gitclient`'s.

#![forbid(unsafe_code)]

pub mod preflight;
pub mod state_files;
