//! The views a spec can open by name.

mod probe;

use std::sync::Arc;

use gpui::{AnyView, App, AppContext as _, Global, Window};
use kira_backend::fake::Fake;

/// What a view gets besides its arguments.
pub(crate) struct Env {
    pub(crate) backend: Arc<Fake>,
    /// The key the driver gives the window, as the web's `window.name`.
    pub(crate) window_key: String,
}

impl Global for Env {}

pub(crate) fn build(
    name: &str,
    args: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    match name {
        "grid" => Some(grid::build(grid::parse_args(args), window, cx).into()),
        "probe" => Some(cx.new(|cx| probe::Probe::new(window, cx)).into()),
        _ => None,
    }
}

pub(crate) const BUILT: [&str; 2] = ["grid", "probe"];
