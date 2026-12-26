//! One cached answer as a view reads it.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Context, Subscription};
use kira_backend::CallError;
use kira_wire::{Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::client::{Client, Keep};
use crate::gate;
use crate::key::Key;

/// What a view renders.
pub struct State<'a, R> {
    pub data: Option<&'a R>,
    /// The last failure. Old data stays beside it.
    pub error: Option<&'a CallError>,
    /// The first fetch, with no data yet.
    pub loading: bool,
    /// Any fetch in flight.
    pub refreshing: bool,
}

/// A view's hold on one key. Dropping it ends the subscription.
pub struct Query<R: 'static> {
    inner: swr_gpui::Query<R, CallError>,
    /// Watches a gated read end.
    _gate: Option<Subscription>,
}

impl<R> Query<R>
where
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    pub fn new<A: 'static>(key: &Key<A, R>, keep: Keep, cx: &mut App) -> Self {
        let client = cx.global::<Client>();
        let backend = client.backend.clone();
        let method = Method::<Json, R>::new(key.method().name());
        let args = key.args().clone();
        let handle = client.swr.subscribe_eq(
            key.segments(),
            move |_| backend.call(method, args.clone()).wait(),
            keep.options(),
        );
        let inner = swr_gpui::Query::from_handle(handle, cx);
        let _gate = gate::gated(key.method().name()).map(|name| {
            let state = inner.state().downgrade();
            gate::join(
                name,
                Rc::new(move |cx: &App| Some(state.upgrade()?.read(cx).is_validating)),
                cx,
            );
            // A read owed since the last reader left is paid now.
            gate::settle(name, cx);
            cx.observe(inner.state(), move |_, cx| gate::settle(name, cx))
        });
        Self { inner, _gate }
    }

    pub fn state<'a>(&'a self, cx: &'a App) -> State<'a, R> {
        let state = self.inner.read(cx);
        State {
            data: state.data.as_deref(),
            error: state.error.as_deref(),
            loading: state.is_loading,
            refreshing: state.is_validating,
        }
    }

    /// The answer itself, for a reader that keeps it past `cx` without copying it.
    pub fn shared(&self, cx: &App) -> Option<Arc<R>> {
        self.inner.read(cx).data.clone()
    }

    /// Runs `run` on every change, for a view that keeps something built from the answer.
    pub fn on_change<V: 'static>(
        &self,
        cx: &mut Context<V>,
        run: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> Subscription {
        cx.observe(self.inner.state(), move |view, _, cx| run(view, cx))
    }

    /// The read of `method` with `args`. None when the arguments do not encode, which is logged.
    pub fn open<A: Serialize + 'static>(
        method: Method<A, R>,
        args: &A,
        keep: Keep,
        cx: &mut App,
    ) -> Option<Self> {
        match Key::new(method, args) {
            Ok(key) => Some(Self::new(&key, keep, cx)),
            Err(error) => {
                eprintln!(
                    "warn [query] {} arguments do not encode: {error}",
                    method.name()
                );
                None
            }
        }
    }

    /// [`Query::open`], redrawing `V` while the subscription lives.
    pub fn watched<A: Serialize + 'static, V: 'static>(
        method: Method<A, R>,
        args: &A,
        keep: Keep,
        cx: &mut Context<V>,
    ) -> (Option<Self>, Option<Subscription>) {
        let query = Self::open(method, args, keep, cx);
        let observed = query.as_ref().map(|query| query.observe(cx));
        (query, observed)
    }

    /// Renders `V` again on every change.
    pub fn observe<V: 'static>(&self, cx: &mut Context<V>) -> Subscription {
        cx.observe(self.inner.state(), |_, _, cx| cx.notify())
    }
}

/// The answer of a read that may not have opened.
pub trait Answer<R> {
    fn data<'a>(&'a self, cx: &'a App) -> Option<&'a R>;
}

impl<R> Answer<R> for Option<Query<R>>
where
    R: DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    fn data<'a>(&'a self, cx: &'a App) -> Option<&'a R> {
        self.as_ref()?.state(cx).data
    }
}
