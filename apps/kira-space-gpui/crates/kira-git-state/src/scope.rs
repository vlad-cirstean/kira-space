//! What the state entities share: a call on the window, latest-wins reloads on repo changes, and
//! flows that finish whether or not anyone waits for them.

use std::rc::Rc;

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

/// Runs `handle` for each event of `channel` about the repository `repo_id` answers with, and
/// `lost` when such an event may have gone: one was refused, or events were dropped.
pub(crate) fn on_repo_event<V: 'static, E: DeserializeOwned + 'static>(
    channel: Channel<E>,
    cx: &mut Context<V>,
    repo_id: fn(&V) -> Option<&str>,
    event_repo: fn(&E) -> &str,
    handle: impl Fn(&mut V, E, &mut Context<V>) + 'static,
    lost: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
) -> Subscription {
    let this = cx.weak_entity();
    let refused = lost.clone();
    let events = hub::subscribe(channel, cx, move |push, cx| {
        this.update(cx, |this, cx| match push.payload {
            Ok(event) if repo_id(this) == Some(event_repo(&event)) => handle(this, event, cx),
            Ok(_) => {}
            Err(_) if repo_id(this).is_some() => refused(this, cx),
            Err(_) => {}
        })
        .ok();
    });
    let this = cx.weak_entity();
    let dropped = hub::on_resync(cx, move |cx| {
        this.update(cx, |this, cx| {
            if repo_id(this).is_some() {
                lost(this, cx);
            }
        })
        .ok();
    });
    Subscription::join(events, dropped)
}

/// Runs `changed` for each change to the repository, with the change's kind. A lost event could
/// have been any change, so it runs `changed` with every kind acted on.
pub fn on_repo_changed<V: 'static>(
    cx: &mut Context<V>,
    repo_id: fn(&V) -> Option<&str>,
    changed: impl Fn(&mut V, &str, &mut Context<V>) + 'static,
) -> Subscription {
    let changed = Rc::new(changed);
    let lost = changed.clone();
    on_repo_event(
        channels::GIT_REPO_CHANGED,
        cx,
        repo_id,
        |event| &event.repo_id,
        move |this, event, cx| changed(this, &event.kind, cx),
        move |this, cx| {
            lost(this, "refsChanged", cx);
            lost(this, "changeRequestsChanged", cx);
        },
    )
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

/// Follows a type's `repo_id`, or its `target`'s, and reloads it; `=> method` runs that instead.
macro_rules! follows_refs {
    ($ty:ty) => {
        follows_refs!($ty => reload);
    };
    ($ty:ty => $moved:ident) => {
        follows_refs!($ty, |this| this.repo_id.as_deref(), $moved);
    };
    ($ty:ty, |$this:ident| $repo:expr) => {
        follows_refs!($ty, |$this| $repo, reload);
    };
    ($ty:ty, |$this:ident| $repo:expr, $moved:ident) => {
        impl $crate::scope::RefsFollower for $ty {
            fn followed_repo(&self) -> Option<&str> {
                let $this = self;
                $repo
            }

            fn refs_moved(&mut self, cx: &mut gpui::Context<Self>) {
                self.$moved(cx);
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

/// A listing of one target, read again when the target changes or its repository moves.
pub(crate) trait TargetListing: 'static + Sized {
    type Target: Clone;
    type Read: 'static;
    fn target_slot(&mut self) -> &mut Option<Self::Target>;
    /// The read in flight and why the last one failed.
    fn read_slots(&mut self) -> (&mut Option<Task<()>>, &mut Option<String>);
    fn fetch(
        &self,
        target: Self::Target,
        cx: &mut Context<Self>,
    ) -> Task<Result<Self::Read, CallError>>;
    fn listed(&mut self, read: Self::Read, cx: &mut Context<Self>);

    /// Switches to `target` and reads it; the owner has dropped the old one's state.
    fn retarget(&mut self, target: Option<Self::Target>, cx: &mut Context<Self>) {
        *self.target_slot() = target;
        *self.read_slots().1 = None;
        self.read_target(cx);
        cx.notify();
    }

    fn read_target(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target_slot().clone() else {
            return;
        };
        let call = self.fetch(target, cx);
        *self.read_slots().0 = Some(reading(call, cx, |this: &mut Self, read, cx| {
            *this.read_slots().0 = None;
            match read {
                Ok(read) => {
                    *this.read_slots().1 = None;
                    this.listed(read, cx);
                }
                Err(error) => *this.read_slots().1 = Some(error),
            }
        }));
    }
}

/// [`TargetListing`]'s slots for a type holding `target`, `loading` and `load_error`.
macro_rules! target_slots {
    () => {
        fn target_slot(&mut self) -> &mut Option<Self::Target> {
            &mut self.target
        }

        fn read_slots(&mut self) -> (&mut Option<gpui::Task<()>>, &mut Option<String>) {
            (&mut self.loading, &mut self.load_error)
        }
    };
}
pub(crate) use target_slots;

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

/// [`request!`] whose params name only the repo `$self` follows; `None` while it has none.
macro_rules! repo_request {
    ($self:ident, $method:ident, $args:ident, $params:ident, $cx:expr) => {
        $self.repo_id.clone().map(|repo_id| {
            $crate::scope::request!(
                $self.window,
                $method,
                $args,
                kira_wire::gitrpc::$params { repo_id },
                $cx
            )
        })
    };
}
pub(crate) use repo_request;
