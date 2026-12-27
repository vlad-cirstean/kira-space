//! Waits for one call and hands its answer to the view. The caller keeps the task, which drops the
//! wait with it, or detaches it.

use std::fmt::Display;
use std::future::Future;

use gpui::{Context, Task, Window};

use crate::log;

/// `then` gets the answer and the view is notified. A gone view hears nothing.
pub fn answered<V: 'static, T: 'static>(
    reply: impl Future<Output = T> + 'static,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let answer = reply.await;
        this.update(cx, |this, cx| {
            then(this, answer, cx);
            cx.notify();
        })
        .ok();
    })
}

/// [`answered`] whose `then` gets the window. A closed window counts as a gone view.
pub fn answered_in<V: 'static, T: 'static>(
    reply: impl Future<Output = T> + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        let answer = reply.await;
        this.update_in(cx, |this, window, cx| {
            then(this, answer, window, cx);
            cx.notify();
        })
        .ok();
    })
}

/// A read that nothing shows the failure of: `apply` takes the answer; a failure is only logged.
pub fn listed<V: 'static, T: 'static, E: Display + 'static>(
    reply: impl Future<Output = Result<T, E>> + 'static,
    cx: &mut Context<V>,
    scope: &'static str,
    failed: &'static str,
    apply: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) -> Task<()> {
    answered(reply, cx, move |this, answer, cx| match answer {
        Ok(read) => apply(this, read, cx),
        Err(error) => log::warn(scope, failed, Some(&error)),
    })
}
