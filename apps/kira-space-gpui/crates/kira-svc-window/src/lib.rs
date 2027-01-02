//! Windows of the app, quit, and what runs when a window closes: `LifecycleService` and
//! `WindowsService`, the shell the app reports to and the window list the prompt router asks.

#![forbid(unsafe_code)]

mod app_info;
mod bounds;
mod closing;
mod first;
mod hotkey;
mod lane;
mod link;
mod place;
mod quit;
mod registry;
mod service;
mod work;

pub use app_info::AppService;
pub use hotkey::on_wayland;
pub use link::LinkService;
pub use service::{Deps, WindowService};
pub use work::{LiveWork, SystemWoke, WindowClosed, Work, WorkKind};
