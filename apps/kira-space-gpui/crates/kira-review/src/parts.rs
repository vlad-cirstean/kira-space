//! What the file and diff views both draw and do.

use gpui::{Context, Div, Styled as _, Task, Window, div, px};
use kira_ui::tokens::{colours, lengths};

/// The strip of actions over a file or a diff.
pub(crate) fn toolbar() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_4))
        .px(px(lengths::S_4))
        .py(px(lengths::S_2))
        .border_b_1()
        .border_color(colours::BORDER.hsla())
}

/// Hands `read`'s answer back to the view, if it still stands in a window.
pub(crate) fn when_read<V: 'static, T: 'static>(
    read: Task<T>,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) {
    cx.spawn_in(window, async move |this, cx| {
        let answer = read.await;
        this.update_in(cx, |this, window, cx| then(this, answer, window, cx))
            .ok();
    })
    .detach();
}
