//! Popups the backend routes to a window: the pending queue, the router, desktop notes and
//! `PromptsService`. A prompt carries kind, reference and title, never a statement, git's text, a
//! pairing code or parameters: its note shows on a locked screen.

#![forbid(unsafe_code)]

mod note;
mod pending;
mod router;
mod service;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
mod windows;

#[cfg(test)]
mod tests;

pub use note::Notes;
pub use pending::Pending;
pub use router::{Opened, Router};
pub use service::PromptsService;
pub use windows::Windows;
