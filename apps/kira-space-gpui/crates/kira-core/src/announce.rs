//! The window's polite live region: an outcome with no visible home, such as a menu copy.

use gpui::{
    App, Global, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use kira_ui::mark::{mark, text, unseen};

#[derive(Default)]
struct Announcement(SharedString);

impl Global for Announcement {}

pub fn announce(message: impl Into<SharedString>, cx: &mut App) {
    cx.set_global(Announcement(message.into()));
    cx.refresh_windows();
}

/// The region a window draws once. It reads to a screen reader and draws nothing.
pub fn region(cx: &App) -> impl IntoElement {
    let message = cx
        .try_global::<Announcement>()
        .map(|a| a.0.clone())
        .unwrap_or_default();
    mark(
        "app-live-region",
        div()
            .id("app-live-region")
            .role(Role::Status)
            .aria_label(message.clone())
            .absolute()
            .size(px(1.0))
            .overflow_hidden()
            .text_color(unseen())
            .child(text(message)),
    )
}
