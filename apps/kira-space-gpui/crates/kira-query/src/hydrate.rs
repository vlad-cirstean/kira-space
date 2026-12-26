//! A snapshot followed by its events: subscribe, fetch, newest wins.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_wire::{Channel, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::client::Client;
use crate::hub::{self, Signal};

/// What a view renders: the newest whole state, and the last failure beside it.
pub struct Live<T> {
    pub value: Option<T>,
    pub error: Option<CallError>,
    /// The first snapshot, with no value yet.
    pub loading: bool,
    /// An event came since the snapshot was asked for, so the snapshot is older.
    pushed: bool,
    fetch: Option<Task<()>>,
}

/// A view's hold on one pushed state. Dropping it ends the subscription.
#[must_use = "dropping the hold ends the subscription"]
pub struct Hydrated<T: 'static> {
    live: Entity<Live<T>>,
    _push: Subscription,
    _signals: Subscription,
    refetch: Rc<dyn Fn(&mut App)>,
}

impl<T: 'static> Hydrated<T> {
    /// Reads the snapshot again, keeping the value shown until the answer lands. For a state whose
    /// pushes can be dropped.
    pub fn refetch(&self, cx: &mut App) {
        (self.refetch)(cx);
    }

    pub fn state<'a>(&'a self, cx: &'a App) -> &'a Live<T> {
        self.live.read(cx)
    }

    /// Takes a state a call answered with, as a push would.
    pub fn set(&self, value: T, cx: &mut App) {
        self.live.update(cx, |live, cx| {
            live.value = Some(value);
            live.error = None;
            live.pushed = true;
            cx.notify();
        });
    }

    /// Ends with the first value, or with the first failure. For a boot step that must not wait
    /// out a refused call.
    pub fn ready(&self, cx: &mut App) -> Task<Result<(), CallError>> {
        let live = self.live.clone();
        let (changed, wake) = async_channel::bounded(1);
        let watch = cx.observe(&live, move |_, _| {
            changed.try_send(()).ok();
        });
        cx.spawn(async move |cx| {
            let _watch = watch;
            loop {
                let state = cx.update(|cx| {
                    let state = live.read(cx);
                    match (&state.value, &state.error) {
                        (Some(_), _) => Some(Ok(())),
                        (None, Some(error)) => Some(Err(error.clone())),
                        (None, None) => None,
                    }
                });
                if let Some(result) = state {
                    return result;
                }
                if wake.recv().await.is_err() {
                    return Ok(());
                }
            }
        })
    }

    /// Calls `f` on every change, to act on what the view does not render.
    pub fn on_change<V: 'static>(
        &self,
        cx: &mut Context<V>,
        mut f: impl FnMut(&mut V, &mut Context<V>) + 'static,
    ) -> Subscription {
        cx.observe(&self.live, move |view, _, cx| f(view, cx))
    }

    /// Calls `f` on every change for the life of the hold, with no view.
    pub fn watch(&self, cx: &mut App, mut f: impl FnMut(&mut App) + 'static) -> Subscription {
        cx.observe(&self.live, move |_, cx| f(cx))
    }

    /// Renders `V` again on every change.
    pub fn observe<V: 'static>(&self, cx: &mut Context<V>) -> Subscription {
        cx.observe(&self.live, |_, _, cx| cx.notify())
    }
}

/// Reads through a hold a view may not have taken yet: nothing before it, or before the first
/// state.
pub trait Held<T> {
    fn value<'a>(&'a self, cx: &'a App) -> Option<&'a T>;
}

impl<T: 'static> Held<T> for Option<Hydrated<T>> {
    fn value<'a>(&'a self, cx: &'a App) -> Option<&'a T> {
        self.as_ref().and_then(|hold| hold.state(cx).value.as_ref())
    }
}

/// [`Held`] for a list: empty before the first state.
pub trait HeldList<T> {
    fn items<'a>(&'a self, cx: &'a App) -> &'a [T];
}

impl<T: 'static> HeldList<T> for Option<Hydrated<Vec<T>>> {
    fn items<'a>(&'a self, cx: &'a App) -> &'a [T] {
        self.value(cx).map_or(&[], Vec::as_slice)
    }
}

/// Follows `channel`, whose events carry the whole state, from the `snapshot` call on. The
/// subscription starts first, so an event during the call is not lost, and wins over the answer.
pub fn hydrate<A, T>(
    channel: Channel<T>,
    snapshot: Method<A, T>,
    args: A,
    cx: &mut App,
) -> Hydrated<T>
where
    A: Serialize + Clone + 'static,
    T: DeserializeOwned + 'static,
{
    let live = cx.new(|_| Live {
        value: None,
        error: None,
        loading: true,
        pushed: false,
        fetch: None,
    });
    let refetch: Rc<dyn Fn(&mut App)> = {
        let live = live.clone();
        Rc::new(move |cx| fetch(&live, snapshot, args.clone(), cx))
    };
    let weak = live.downgrade();
    let push = hub::subscribe(channel, cx, {
        let weak = weak.clone();
        let refetch = refetch.clone();
        move |push, cx| {
            let lost = push.payload.is_err();
            let held = weak.update(cx, |live, cx| {
                match push.payload {
                    Ok(value) => {
                        live.value = Some(value);
                        live.error = None;
                        live.pushed = true;
                    }
                    Err(error) => live.error = Some(CallError::Decode(error.to_string())),
                }
                cx.notify();
            });
            // A state that cannot be read is newer than what is shown or on its way: read it
            // again, which also drops the older call in flight.
            if lost && held.is_ok() {
                refetch(cx);
            }
        }
    });
    let signals = hub::on_signal(cx, {
        let refetch = refetch.clone();
        move |signal, cx| match signal {
            Signal::Resync => refetch(cx),
            Signal::Gone(gone) => {
                weak.update(cx, |live, cx| {
                    if !matches!(live.error, Some(CallError::BackendGone(_))) {
                        live.error = Some(CallError::BackendGone(gone.clone()));
                        live.loading = false;
                        cx.notify();
                    }
                })
                .ok();
            }
        }
    });
    refetch(cx);
    Hydrated {
        live,
        _push: push,
        _signals: signals,
        refetch,
    }
}

fn fetch<A, T>(live: &Entity<Live<T>>, method: Method<A, T>, args: A, cx: &mut App)
where
    A: Serialize + 'static,
    T: DeserializeOwned + 'static,
{
    let call = cx.global::<Client>().backend.call(method, args);
    live.update(cx, |state, cx| {
        state.pushed = false;
        state.fetch = Some(cx.spawn(async move |this, cx| {
            let answer = call.await;
            this.update(cx, |state, cx| {
                match answer {
                    Ok(value) if !state.pushed => {
                        state.value = Some(value);
                        state.error = None;
                    }
                    Ok(_) => {}
                    Err(error) => state.error = Some(error),
                }
                state.loading = false;
                state.fetch = None;
                cx.notify();
            })
            .ok();
        }));
    });
}
