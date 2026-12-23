//! The views a spec can open by name.

mod log_live;
mod probe;

use std::sync::Arc;

use gpui::{AnyView, App, AppContext as _, Context, Global, Window};
use kira_backend::fake::Fake;
use kira_gallery::Page;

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
        "app" => {
            let env = cx.global::<Env>();
            let (backend, key) = (env.backend.clone(), env.window_key.clone());
            kira_app::start(backend, cx);
            Some(kira_app::window::mount(&key, window, cx))
        }
        "grid" => Some(grid::build(grid::parse_args(args), window, cx).into()),
        "probe" => Some(cx.new(|cx| probe::Probe::new(window, cx)).into()),
        "gallery-log-live" => Some(cx.new(|_| log_live::LogLive::new()).into()),
        _ => gallery_page(name).map(|page| kira_gallery::build(page, window, cx)),
    }
}

/// A gallery view is `gallery-<page>`, the page's name in `kira-gallery`.
fn gallery_page(view: &str) -> Option<Page> {
    view.strip_prefix("gallery-").and_then(Page::parse)
}

pub(crate) fn is_built(view: &str) -> bool {
    matches!(view, "app" | "grid" | "probe" | "gallery-log-live") || gallery_page(view).is_some()
}

/// `cx.listener` for a button press, which carries no event.
fn press<V: 'static>(
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = cx.entity();
    move |window, cx| view.update(cx, |this, cx| handler(this, window, cx))
}
