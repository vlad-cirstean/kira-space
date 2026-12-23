//! Window keys and their GPUI handles; the backend decides close, order and count. Work a window
//! must finish before it closes registers a flush barrier here.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use gpui::{AnyWindowHandle, App, AsyncApp, Global, Subscription};
use kira_query::{client, hub};
use kira_wire::bridge::{
    ConfigSyncWindowArgs, LifecycleFlushedArgs, LifecycleWindowFlushedArgs, OpenedFilesWindowArgs,
};
use kira_wire::{bridge, channels};

use crate::log;

/// What a window shows, set when it opens and never changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowRole {
    #[default]
    Main,
    /// Files opened from outside the app.
    OpenedFiles,
    /// The shared-config review.
    ConfigSyncReview,
}

/// The key the backend knows a window by, with its role.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowIdentity {
    pub key: String,
    pub role: WindowRole,
}

impl WindowIdentity {
    pub fn new(key: impl Into<String>, role: WindowRole) -> Self {
        Self {
            key: key.into(),
            role,
        }
    }

    pub fn is_files_window(&self) -> bool {
        self.role == WindowRole::OpenedFiles
    }

    /// Asks the backend which role `key` has.
    pub async fn resolve(key: String, cx: &mut AsyncApp) -> Self {
        let files = cx.update(|cx| {
            client::call(
                bridge::OPENED_FILES_SERVICE_IS_FILES_WINDOW,
                (OpenedFilesWindowArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        if files.await.unwrap_or(false) {
            return Self::new(key, WindowRole::OpenedFiles);
        }
        let review = cx.update(|cx| {
            client::call(
                bridge::CONFIG_SYNC_SERVICE_IS_REVIEW_WINDOW,
                (ConfigSyncWindowArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        let role = if review.await.unwrap_or(false) {
            WindowRole::ConfigSyncReview
        } else {
            WindowRole::Main
        };
        Self::new(key, role)
    }
}

struct Entry {
    handle: AnyWindowHandle,
    role: WindowRole,
}

/// The open windows by backend key.
#[derive(Default)]
pub struct Windows {
    by_key: BTreeMap<String, Entry>,
}

impl Global for Windows {}

impl Windows {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
    }

    pub fn register(identity: &WindowIdentity, handle: AnyWindowHandle, cx: &mut App) {
        cx.global_mut::<Self>().by_key.insert(
            identity.key.clone(),
            Entry {
                handle,
                role: identity.role,
            },
        );
    }

    pub fn unregister(key: &str, cx: &mut App) {
        cx.global_mut::<Self>().by_key.remove(key);
    }

    pub fn handle(key: &str, cx: &App) -> Option<AnyWindowHandle> {
        cx.global::<Self>().by_key.get(key).map(|e| e.handle)
    }

    pub fn role(key: &str, cx: &App) -> Option<WindowRole> {
        cx.global::<Self>().by_key.get(key).map(|e| e.role)
    }

    pub fn keys(cx: &App) -> Vec<String> {
        cx.global::<Self>().by_key.keys().cloned().collect()
    }
}

#[derive(Default)]
struct DoneState {
    done: bool,
    wakers: Vec<Waker>,
}

/// A future that ends when some work does, for a flush barrier to return. Every clone ends
/// together.
#[derive(Clone, Default)]
pub struct Done(Rc<RefCell<DoneState>>);

impl Done {
    pub fn new() -> Self {
        Self::default()
    }

    /// A `Done` that has ended.
    pub fn ended() -> Self {
        let done = Self::new();
        done.finish();
        done
    }

    pub fn finish(&self) {
        let wakers = {
            let mut state = self.0.borrow_mut();
            state.done = true;
            std::mem::take(&mut state.wakers)
        };
        for waker in wakers {
            waker.wake();
        }
    }

    pub fn is_done(&self) -> bool {
        self.0.borrow().done
    }
}

impl Future for Done {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.borrow_mut();
        if state.done {
            Poll::Ready(())
        } else {
            state.wakers.push(cx.waker().clone());
            Poll::Pending
        }
    }
}

type Barrier = Rc<dyn Fn(&mut App) -> Pin<Box<dyn Future<Output = ()>>>>;

#[derive(Default)]
struct Barriers {
    by_window: HashMap<String, Vec<(u64, Barrier)>>,
    next: u64,
}

/// Work a window finishes before the backend closes it: a barrier starts its work when called and
/// returns a future that ends with it.
#[derive(Clone, Default)]
pub struct FlushBarriers(Rc<RefCell<Barriers>>);

impl Global for FlushBarriers {}

/// A barrier's hold on its window. Dropping it removes the barrier.
#[must_use = "dropping a flush handle removes the barrier"]
pub struct FlushHandle {
    window: String,
    token: u64,
    barriers: Rc<RefCell<Barriers>>,
}

impl Drop for FlushHandle {
    fn drop(&mut self) {
        if let Some(list) = self.barriers.borrow_mut().by_window.get_mut(&self.window) {
            list.retain(|(token, _)| *token != self.token);
        }
    }
}

impl FlushBarriers {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
    }

    pub fn add(
        window: &str,
        barrier: impl Fn(&mut App) -> Pin<Box<dyn Future<Output = ()>>> + 'static,
        cx: &App,
    ) -> FlushHandle {
        let barriers = cx.global::<Self>().0.clone();
        let token = {
            let mut inner = barriers.borrow_mut();
            inner.next += 1;
            let token = inner.next;
            inner
                .by_window
                .entry(window.to_owned())
                .or_default()
                .push((token, Rc::new(barrier)));
            token
        };
        FlushHandle {
            window: window.to_owned(),
            token,
            barriers,
        }
    }

    /// Starts every barrier of `window` at once; the future ends when all have.
    pub fn run(window: &str, cx: &mut App) -> Pin<Box<dyn Future<Output = ()>>> {
        let list: Vec<Barrier> = cx
            .global::<Self>()
            .0
            .borrow()
            .by_window
            .get(window)
            .map(|list| list.iter().map(|(_, b)| b.clone()).collect())
            .unwrap_or_default();
        let futures: Vec<_> = list.iter().map(|barrier| barrier(cx)).collect();
        Box::pin(async move {
            for future in futures {
                future.await;
            }
        })
    }

    fn windows(cx: &App) -> Vec<String> {
        cx.global::<Self>()
            .0
            .borrow()
            .by_window
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(key, _)| key.clone())
            .collect()
    }
}

/// The two flush events, held for the app's life.
pub struct FlushWiring {
    _subscriptions: [Subscription; 2],
}

impl Global for FlushWiring {}

impl FlushWiring {
    /// Answers the backend's flush events once the window's barriers end: the app's before it
    /// quits, a window's before it closes. Once, after `hub::install`.
    pub fn install(cx: &mut App) {
        FlushBarriers::install(cx);
        let app = hub::subscribe(channels::APP_FLUSH_BEFORE_CLOSE, cx, |_, cx| {
            for key in FlushBarriers::windows(cx) {
                let flushed = FlushBarriers::run(&key, cx);
                cx.spawn(async move |cx| {
                    flushed.await;
                    let call = cx.update(|cx| {
                        client::call(
                            bridge::LIFECYCLE_SERVICE_FLUSHED,
                            (LifecycleFlushedArgs { window_key: key },),
                            cx,
                        )
                    });
                    if let Err(error) = call.await {
                        log::warn("windows", "flush answer failed", Some(&error));
                    }
                })
                .detach();
            }
        });
        let window = hub::subscribe(channels::WINDOW_FLUSH_BEFORE_CLOSE, cx, |push, cx| {
            let Some(key) = push.window else { return };
            let flushed = FlushBarriers::run(&key, cx);
            cx.spawn(async move |cx| {
                flushed.await;
                let call = cx.update(|cx| {
                    client::call(
                        bridge::LIFECYCLE_SERVICE_WINDOW_FLUSHED,
                        (LifecycleWindowFlushedArgs { window_key: key },),
                        cx,
                    )
                });
                if let Err(error) = call.await {
                    log::warn("windows", "window flush answer failed", Some(&error));
                }
            })
            .detach();
        });
        cx.set_global(Self {
            _subscriptions: [app, window],
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Duration;

    use gpui::TestAppContext;
    use kira_backend::Backend;
    use kira_backend::fake::Fake;
    use kira_query::{client, hub};
    use kira_wire::{bridge, channels};

    use super::{FlushBarriers, FlushWiring};

    #[gpui::test]
    fn a_window_flush_answers_after_its_barriers(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.on(bridge::LIFECYCLE_SERVICE_WINDOW_FLUSHED, |_| Ok(()));
        let backend: Arc<dyn Backend> = fake.clone();
        let ended = Rc::new(Cell::new(false));
        let handle = {
            let ended = ended.clone();
            let executor = cx.executor();
            cx.update(|cx| {
                client::install(backend, cx);
                hub::install(fake.events(), cx);
                FlushWiring::install(cx);
                FlushBarriers::add(
                    "w1",
                    move |_| {
                        let ended = ended.clone();
                        let executor = executor.clone();
                        Box::pin(async move {
                            executor.timer(Duration::from_millis(50)).await;
                            ended.set(true);
                        })
                    },
                    cx,
                )
            })
        };
        fake.emit(kira_backend::message::Event {
            channel: channels::WINDOW_FLUSH_BEFORE_CLOSE.name().into(),
            window: Some("w1".into()),
            focused: false,
            payload: serde_json::Value::Null,
        });
        cx.run_until_parked();
        let answered = || {
            fake.calls()
                .iter()
                .filter(|c| c.method == "LifecycleService.WindowFlushed")
                .count()
        };
        assert_eq!(answered(), 0);
        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        assert!(ended.get());
        assert_eq!(answered(), 1);
        drop(handle);
    }
}
