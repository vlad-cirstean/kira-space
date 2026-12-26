//! The window's polite live region: an outcome with no visible home, such as a menu copy.

use gpui::{
    App, ClipboardItem, Global, InteractiveElement as _, IntoElement, Role, SharedString,
    StatefulInteractiveElement as _,
};
use kira_ui::{mark, sr_only};

#[derive(Default)]
struct Announcement(SharedString);

impl Global for Announcement {}

pub fn announce(message: impl Into<SharedString>, cx: &mut App) {
    cx.set_global(Announcement(message.into()));
    cx.refresh_windows();
}

/// Puts `text` on the clipboard and says `said`: a copy that changes nothing on screen.
pub fn copy(text: String, said: impl Into<SharedString>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    announce(said, cx);
}

/// The region a window draws once. It reads to a screen reader and draws nothing.
pub fn region(cx: &App) -> impl IntoElement {
    let message = cx
        .try_global::<Announcement>()
        .map(|a| a.0.clone())
        .unwrap_or_default();
    mark(
        "app-live-region",
        sr_only(message.clone())
            .id("app-live-region")
            .role(Role::Status)
            .aria_label(message),
    )
}
