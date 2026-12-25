//! What the state entities share: a call on the window, latest-wins reloads on repo changes, and
//! flows that finish whether or not anyone waits for them.

use gpui::{Context, Subscription, Task};
use kira_backend::CallError;
use kira_core::log;
use kira_query::hub;
use kira_wire::{Channel, channels};
use serde::de::DeserializeOwned;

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

/// Runs `handle` for each event of `channel` about the repository `repo_id` answers with.
pub(crate) fn on_repo_event<V: 'static, E: DeserializeOwned + 'static>(
    channel: Channel<E>,
    cx: &mut Context<V>,
    repo_id: fn(&V) -> Option<&str>,
    event_repo: fn(&E) -> &str,
    handle: impl Fn(&mut V, E, &mut Context<V>) + 'static,
) -> Subscription {
    let this = cx.weak_entity();
    hub::subscribe(channel, cx, move |push, cx| {
        let Ok(event) = push.payload else {
            return;
        };
        this.update(cx, |this, cx| {
            if repo_id(this) == Some(event_repo(&event)) {
                handle(this, event, cx);
            }
        })
        .ok();
    })
}

/// Runs `changed` for each change to the repository, with the change's kind. A refused event
/// could have been any change to any repository, so it runs `changed` with every kind acted on.
pub fn on_repo_changed<V: 'static>(
    cx: &mut Context<V>,
    repo_id: fn(&V) -> Option<&str>,
    changed: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
) -> Subscription {
    let this = cx.weak_entity();
    hub::subscribe(channels::GIT_REPO_CHANGED, cx, move |push, cx| {
        this.update(cx, |this, cx| match push.payload {
            Ok(event) if repo_id(this) == Some(&event.repo_id) => changed(this, &event.kind, cx),
            Ok(_) => {}
            Err(_) if repo_id(this).is_some() => {
                changed(this, "refsChanged", cx);
                changed(this, "changeRequestsChanged", cx);
            }
            Err(_) => {}
        })
        .ok();
    })
}

/// State of one repository that is read again when its refs move.
pub(crate) trait RefsFollower: 'static + Sized {
    fn followed_repo(&self) -> Option<&str>;
    fn refs_moved(&mut self, cx: &mut Context<Self>);
}

pub(crate) fn on_refs_changed<V: RefsFollower>(cx: &mut Context<V>) -> Subscription {
    on_repo_changed(cx, V::followed_repo, |this, kind, cx| {
        if kind == "refsChanged" {
            this.refs_moved(cx);
        }
    })
}

/// Follows a type's `repo_id`, or its `target`'s, and reloads it.
macro_rules! follows_refs {
    ($ty:ty) => {
        follows_refs!($ty, |this| this.repo_id.as_deref());
    };
    ($ty:ty, |$this:ident| $repo:expr) => {
        impl $crate::scope::RefsFollower for $ty {
            fn followed_repo(&self) -> Option<&str> {
                let $this = self;
                $repo
            }

            fn refs_moved(&mut self, cx: &mut gpui::Context<Self>) {
                self.reload(cx);
            }
        }
    };
}
pub(crate) use follows_refs;

/// A follower that holds its repository id and one listing of it.
pub(crate) trait RepoListing: RefsFollower {
    fn repo_slot(&mut self) -> &mut Option<String>;
    fn forget(&mut self);

    /// Switches to `repo_id`, reading it, or drops the listing with none.
    fn follow_repo(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        let some = repo_id.is_some();
        *self.repo_slot() = repo_id;
        if some {
            self.refs_moved(cx);
        } else {
            self.forget();
            cx.notify();
        }
    }
}

/// Runs a list read: `apply` takes the answer; a failure is only logged.
pub(crate) fn listing<V: 'static, T: 'static>(
    call: Task<Result<T, CallError>>,
    cx: &mut Context<V>,
    scope: &'static str,
    failed: &'static str,
    apply: impl FnOnce(&mut V, T) + 'static,
) -> Task<()> {
    reading(call, cx, move |this, read, _| match read {
        Ok(listed) => apply(this, listed),
        Err(error) => log::warn(scope, failed, Some(&error)),
    })
}

/// Runs a detail read: `apply` takes the answer, or the error's text, and the view is told.
pub(crate) fn reading<V: 'static, T: 'static>(
    call: Task<Result<T, CallError>>,
    cx: &mut Context<V>,
    apply: impl FnOnce(&mut V, Result<T, String>, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let read = call.await;
        this.update(cx, |this, cx| {
            apply(this, read.map_err(|error| error.to_string()), cx);
            cx.notify();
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
