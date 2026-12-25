//! What the file and diff views both draw and do.

use gpui::{Context, Task, Window};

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
