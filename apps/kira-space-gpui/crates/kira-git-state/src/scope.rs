//! What the state entities share: a call on the window, latest-wins reloads on repo changes, and
//! flows that finish whether or not anyone waits for them.

use gpui::{Context, Subscription, Task};
use kira_query::hub;
use kira_wire::channels;

/// A finished flow's answer. Dropping it leaves the flow running.
pub type Done<T> = async_channel::Receiver<T>;

/// Lets `task` run to its end and hands its value to whoever still listens.
pub(crate) fn finish<V: 'static, T: 'static>(task: Task<T>, cx: &mut Context<V>) -> Done<T> {
    let (done, answer) = async_channel::bounded(1);
    cx.spawn(async move |_, _| {
        done.try_send(task.await).ok();
    })
    .detach();
    answer
}

/// Runs `changed` for each change to the repository `repo_id` answers with.
pub(crate) fn on_repo_changed<V: 'static>(
    cx: &mut Context<V>,
    repo_id: fn(&V) -> Option<&str>,
    changed: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
) -> Subscription {
    let this = cx.weak_entity();
    hub::subscribe(channels::GIT_REPO_CHANGED, cx, move |push, cx| {
        let Ok(event) = push.payload else {
            return;
        };
        this.update(cx, |this, cx| {
            if repo_id(this) == Some(&event.repo_id) {
                changed(this, &event.kind, cx);
            }
        })
        .ok();
    })
}

/// Calls a git method on a window entity with `params`.
macro_rules! request {
    ($window:expr, $method:ident, $args:ident, $params:expr, $cx:expr) => {{
        let params = $params;
        $window.update($cx, |window, cx| {
            window.call(
                kira_wire::bridge::$method,
                move |window_key| kira_wire::bridge::$args { window_key, params },
                cx,
            )
        })
    }};
}
pub(crate) use request;
