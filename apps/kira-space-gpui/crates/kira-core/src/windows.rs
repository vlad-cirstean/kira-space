//! Window keys and their GPUI handles; the backend decides close, order and count. Work a window
//! must finish before it closes registers a flush barrier here.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use gpui::{AnyWindowHandle, App, AsyncApp, Global, Subscription};
use kira_backend::{Call, CallError};
use kira_query::{client, hub};
use kira_wire::bridge::{
    CaptureWindowArgs, ConfigSyncWindowArgs, LifecycleFlushedArgs, LifecycleWindowFlushedArgs,
    OpenedFilesWindowArgs,
};
use kira_wire::{adewire, bridge, channels};

use crate::log;

/// What a window shows, set when it opens and never changed. One role per window kind of the
/// web's `mountShell`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowRole {
    #[default]
    Main,
    /// Files opened from outside the app.
    OpenedFiles,
    /// The shared-config review.
    ConfigSyncReview,
    /// The quick-capture popup.
    Capture,
    /// The review of one task branch.
    AdeReview,
    /// The files of one task branch.
    TaskFiles,
    /// A proof window; it boots only what it shows.
    Proof,
}

/// A proof window's key starts with this.
pub const PROOF_WINDOW_PREFIX: &str = "proof-";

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

    /// Asks the backend which role `key` has. A failed call is an error: a guessed role would
    /// load another window's tabs and save over them.
    pub async fn resolve(key: String, cx: &mut AsyncApp) -> Result<Self, CallError> {
        if key.starts_with(PROOF_WINDOW_PREFIX) {
            return Ok(Self::new(key, WindowRole::Proof));
        }
        let files = cx.update(|cx| {
            client::call(
                bridge::OPENED_FILES_SERVICE_IS_FILES_WINDOW,
                (OpenedFilesWindowArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        if files.await? {
            return Ok(Self::new(key, WindowRole::OpenedFiles));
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
        if review.await? {
            return Ok(Self::new(key, WindowRole::ConfigSyncReview));
        }
        let capture = cx.update(|cx| {
            client::call(
                bridge::CAPTURE_SERVICE_WINDOW_ITEM,
                (CaptureWindowArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        if capture.await?.is_some() {
            return Ok(Self::new(key, WindowRole::Capture));
        }
        let task_review = cx.update(|cx| {
            client::call(
                bridge::ADE_TASK_SERVICE_REVIEW_WINDOW_TARGET,
                (adewire::WindowKeyArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        if task_review.await?.is_some() {
            return Ok(Self::new(key, WindowRole::AdeReview));
        }
        let task_files = cx.update(|cx| {
            client::call(
                bridge::ADE_TASK_SERVICE_FILES_WINDOW_TARGET,
                (adewire::WindowKeyArgs {
                    window_key: key.clone(),
                },),
                cx,
            )
        });
        let role = if task_files.await?.is_some() {
            WindowRole::TaskFiles
        } else {
            WindowRole::Main
        };
        Ok(Self::new(key, role))
    }
}

struct Entry {
    handle: AnyWindowHandle,
    /// Unknown until the window's boot resolved it.
    role: Option<WindowRole>,
}

/// The open windows by backend key: the one registry of handles and roles.
#[derive(Default)]
pub struct Windows {
    by_key: BTreeMap<String, Entry>,
}

impl Global for Windows {}

impl Windows {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
    }

    pub fn register(key: &str, handle: AnyWindowHandle, cx: &mut App) {
        cx.global_mut::<Self>()
            .by_key
            .insert(key.to_owned(), Entry { handle, role: None });
    }

    /// Records the role the window's boot resolved.
    pub fn set_role(key: &str, role: WindowRole, cx: &mut App) {
        if let Some(entry) = cx.global_mut::<Self>().by_key.get_mut(key) {
            entry.role = Some(role);
        }
    }

    pub fn unregister(key: &str, cx: &mut App) {
        cx.global_mut::<Self>().by_key.remove(key);
    }

    pub fn handle(key: &str, cx: &App) -> Option<AnyWindowHandle> {
        cx.global::<Self>().by_key.get(key).map(|e| e.handle)
    }

    /// The key of the window `id` shows.
    pub fn key_of(id: gpui::WindowId, cx: &App) -> Option<String> {
        Self::keys(cx)
            .into_iter()
            .find(|key| Self::handle(key, cx).is_some_and(|held| held.window_id() == id))
    }

    pub fn role(key: &str, cx: &App) -> Option<WindowRole> {
        cx.global::<Self>().by_key.get(key)?.role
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
        let by_window = &mut self.barriers.borrow_mut().by_window;
        if let Some(list) = by_window.get_mut(&self.window) {
            list.retain(|(token, _)| *token != self.token);
            // An empty list would keep a closed window counted as one still to flush.
            if list.is_empty() {
                by_window.remove(&self.window);
            }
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

    /// Every window the app has: the open ones and any that holds a barrier. One without a barrier
    /// answers at once.
    fn windows(cx: &App) -> Vec<String> {
        let mut keys = Windows::keys(cx);
        keys.extend(cx.global::<Self>().0.borrow().by_window.keys().cloned());
        keys.sort();
        keys.dedup();
        keys
    }
}

/// Runs the barriers of `key`, then sends the answer.
fn flush_then_answer(
    key: String,
    what: &'static str,
    answer: impl Fn(String, &mut App) -> Call<()> + 'static,
    cx: &mut App,
) {
    let flushed = FlushBarriers::run(&key, cx);
    cx.spawn(async move |cx| {
        flushed.await;
        let call = cx.update(|cx| answer(key, cx));
        if let Err(error) = call.await {
            log::warn("windows", what, Some(&error));
        }
    })
    .detach();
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
                flush_then_answer(
                    key,
                    "flush answer failed",
                    |window_key, cx| {
                        client::call(
                            bridge::LIFECYCLE_SERVICE_FLUSHED,
                            (LifecycleFlushedArgs { window_key },),
                            cx,
                        )
                    },
                    cx,
                );
            }
        });
        let window = hub::subscribe(channels::WINDOW_FLUSH_BEFORE_CLOSE, cx, |push, cx| {
            let Some(key) = push.window else { return };
            flush_then_answer(
                key,
                "window flush answer failed",
                |window_key, cx| {
                    client::call(
                        bridge::LIFECYCLE_SERVICE_WINDOW_FLUSHED,
                        (LifecycleWindowFlushedArgs { window_key },),
                        cx,
                    )
                },
                cx,
            );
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
    use std::time::Duration;

    use gpui::TestAppContext;
    use kira_backend::fake::Fake;
    use kira_wire::{bridge, channels};

    use super::{FlushBarriers, FlushWiring, Windows};

    #[gpui::test]
    fn a_window_flush_answers_after_its_barriers(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.on(bridge::LIFECYCLE_SERVICE_WINDOW_FLUSHED, |_| Ok(()));
        let ended = Rc::new(Cell::new(false));
        let handle = {
            let ended = ended.clone();
            let executor = cx.executor();
            cx.update(|cx| {
                crate::testing::install_backend(&fake, cx);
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
        let left = cx.update(|cx| cx.global::<FlushBarriers>().0.borrow().by_window.len());
        assert_eq!(left, 0, "a closed window leaves no key");
    }

    #[gpui::test]
    fn an_app_flush_answers_for_each_window_with_or_without_a_barrier(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.on(bridge::LIFECYCLE_SERVICE_FLUSHED, |_| Ok(()));
        let handle = cx.add_window(|_, _| gpui::Empty).into();
        let _barrier = cx.update(|cx| {
            crate::testing::install_backend(&fake, cx);
            Windows::install(cx);
            FlushWiring::install(cx);
            Windows::register("w1", handle, cx);
            Windows::register("w2", handle, cx);
            FlushBarriers::add("w1", |_| Box::pin(async {}), cx)
        });
        fake.emit(kira_backend::message::Event {
            channel: channels::APP_FLUSH_BEFORE_CLOSE.name().into(),
            window: None,
            focused: false,
            payload: serde_json::Value::Null,
        });
        cx.run_until_parked();
        let mut answered: Vec<_> = fake
            .calls()
            .iter()
            .filter(|c| c.method == "LifecycleService.Flushed")
            .map(|c| c.args[0]["windowKey"].as_str().unwrap().to_owned())
            .collect();
        answered.sort();
        assert_eq!(answered, ["w1", "w2"]);
    }
}
