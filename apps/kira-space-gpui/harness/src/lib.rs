//! What the test host shares: app tokens and dark theme, keystroke parsing, mark values, X input.

pub mod hook;
pub mod keys;
mod theme;
mod tokens;
#[cfg(target_os = "linux")]
pub mod xtest;

use gpui::App;
pub use tokens::Tokens;

/// Component init, app theme and the `Tokens` global: what every host does before building a view.
pub fn init(cx: &mut App) {
    gpui_component::init(cx);
    let tokens = Tokens::load();
    theme::apply(&tokens, cx);
    cx.set_global(tokens);
}
