//! The routed update prompt: the window's update dialog, open for as long as the entry is shown.

use gpui::{Context, IntoElement, Render, Window, div};
use kira_core::update::CloseDialogs;
use kira_core::view::overlays::OverlayRegistry;

pub(super) struct UpdatePrompt;

impl UpdatePrompt {
    pub(super) fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let id = window.window_handle().window_id();
        if let Some(dialog) = OverlayRegistry::of(id, cx).map(|o| o.update) {
            dialog.update(cx, |dialog, cx| dialog.open_dialog(cx));
            let update = dialog.read(cx).update().clone();
            cx.on_release(move |_, cx| {
                update.update(cx, |_, cx| cx.emit(CloseDialogs));
            })
            .detach();
        }
        Self
    }
}

impl Render for UpdatePrompt {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
