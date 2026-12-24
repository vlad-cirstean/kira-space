//! What the git dialogs share.

use std::rc::Rc;

use gpui::{App, Window};
use kira_core::view::confirm::ask_discard;

/// The `on_discard` of a dialog with unsaved input: asks, then runs `close`.
pub(crate) fn ask_then(close: impl Fn(&mut App) + 'static) -> impl Fn(&mut Window, &mut App) {
    let close = Rc::new(close);
    move |window, cx| {
        let close = close.clone();
        ask_discard(window, cx, move |cx| close(cx));
    }
}
