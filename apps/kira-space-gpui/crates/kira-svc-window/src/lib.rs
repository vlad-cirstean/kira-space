//! Windows of the app, quit, and what runs when a window closes: `LifecycleService` and
//! `WindowsService`, the shell the app reports to and the window list the prompt router asks.

#![forbid(unsafe_code)]

mod bounds;
mod closing;
mod first;
mod lane;
mod quit;
mod registry;
mod service;
mod work;

pub use service::{Deps, WindowService};
pub use work::{LiveWork, WindowClosed, Work, WorkKind};
