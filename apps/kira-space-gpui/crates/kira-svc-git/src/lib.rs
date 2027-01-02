//! `GitService` and the graph stream: the git views of every window over the shared repository
//! registry.

#![forbid(unsafe_code)]

mod calls;
mod check;
mod error;
pub mod plane;
mod service;
mod settings;
mod windows;

pub use service::{GitService, Options};
pub use settings::Settings;
pub use windows::GitWindows;
