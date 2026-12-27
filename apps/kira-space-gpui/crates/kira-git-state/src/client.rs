//! One window's git calls: the backend's window reset before the first call, then one refcounted
//! hold per repository path. Open and close of one path run in turn, and only the last release
//! closes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Context, Entity, Task};
use kira_backend::CallError;
use kira_core::log;
use kira_core::per_window::PerWindow;
use kira_query::client;
use kira_wire::bridge::{self, GitRepoCloseArgs, GitRepoOpenArgs, GitResetWindowArgs};
use kira_wire::{Method, gitrpc};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// What `repo.open` answered.
pub type Opened = Result<Rc<gitrpc::RepoOpenResult>, CallError>;

/// The backend id of an opened repository.
pub fn repo_id(opened: &gitrpc::RepoOpenResult) -> Option<&str> {
    let repo = opened.repo.as_ref().filter(|_| opened.kind == "ok")?;
    Some(repo.repo_id.as_str())
}

/// A value set once, awaited by any number of readers.
struct Once<T> {
    value: Rc<RefCell<Option<T>>>,
    /// Closes when the value is set.
    set: async_channel::Receiver<()>,
}

impl<T: Clone> Clone for Once<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            set: self.set.clone(),
        }
    }
}

struct Setter<T> {
    value: Rc<RefCell<Option<T>>>,
    _closes: async_channel::Sender<()>,
}

impl<T: Clone> Once<T> {
    fn new() -> (Setter<T>, Self) {
        let value = Rc::new(RefCell::new(None));
        let (tx, set) = async_channel::bounded(1);
        let setter = Setter {
            value: value.clone(),
            _closes: tx,
        };
        (setter, Self { value, set })
    }

    fn peek(&self) -> Option<T> {
        self.value.borrow().clone()
    }

    async fn get(&self) -> Option<T> {
        // Nothing is ever sent: the error means the setter is gone.
        self.set.recv().await.ok();
        self.peek()
    }
}

impl<T> Setter<T> {
    fn set(self, value: T) {
        *self.value.borrow_mut() = Some(value);
    }
}

struct Entry {
    generation: u64,
    count: usize,
    opened: Once<Opened>,
}

/// Releases its path's hold when dropped.
#[must_use = "dropping a hold releases it"]
pub struct RepoHold {
    path: String,
    generation: u64,
    opened: Once<Opened>,
    released: async_channel::Sender<(String, u64)>,
}

impl RepoHold {
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The open's answer, `None` while it runs.
    pub fn peek(&self) -> Option<Opened> {
        self.opened.peek()
    }

    /// The open's answer; `None` only when the window went away first.
    pub fn opened(&self) -> impl Future<Output = Option<Opened>> + use<> {
        let opened = self.opened.clone();
        async move { opened.get().await }
    }
}

impl Drop for RepoHold {
    fn drop(&mut self) {
        let release = (std::mem::take(&mut self.path), self.generation);
        self.released.try_send(release).ok();
    }
}

pub struct GitWindow {
    window_key: String,
    /// The reset running or done; a failed one is run again.
    reset: Option<Once<Result<(), CallError>>>,
    holds: HashMap<String, Entry>,
    /// The end of the last open or close of each path.
    turns: HashMap<String, async_channel::Receiver<()>>,
    generation: u64,
    released: async_channel::Sender<(String, u64)>,
}

impl GitWindow {
    /// The git state of the window `window_key`, made at first use.
    pub fn of(window_key: &str, cx: &mut App) -> Entity<Self> {
        let key = window_key.to_owned();
        PerWindow::of(window_key, cx, |cx| Self::new(key, cx))
    }

    fn new(window_key: String, cx: &mut Context<Self>) -> Self {
        let (released, releases) = async_channel::unbounded::<(String, u64)>();
        cx.spawn(async move |this, cx| {
            while let Ok((path, generation)) = releases.recv().await {
                let alive = this.update(cx, |this, cx| this.release(path, generation, cx));
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            window_key,
            reset: None,
            holds: HashMap::new(),
            turns: HashMap::new(),
            generation: 0,
            released,
        }
    }

    /// Drops the state of a closed window: a later window with its key starts with a new reset.
    pub fn forget(window_key: &str, cx: &mut App) {
        PerWindow::<Self>::forget(window_key, cx);
    }

    pub fn window_key(&self) -> &str {
        &self.window_key
    }

    /// Whether this window holds the repository `id`; its events are the ones to act on.
    pub fn holds_repo(&self, id: &str) -> bool {
        self.holds.values().any(
            |entry| matches!(entry.opened.peek(), Some(Ok(opened)) if repo_id(&opened) == Some(id)),
        )
    }

    /// Ready once the backend dropped what an earlier load of this window left behind.
    fn ready(&mut self, cx: &mut Context<Self>) -> Once<Result<(), CallError>> {
        if let Some(reset) = &self.reset
            && !matches!(reset.peek(), Some(Err(_)))
        {
            return reset.clone();
        }
        let (setter, once) = Once::new();
        self.reset = Some(once.clone());
        let call = client::call(
            bridge::GIT_SERVICE_RESET_WINDOW,
            (GitResetWindowArgs {
                window_key: self.window_key.clone(),
            },),
            cx,
        );
        // Detached: a caller that goes away must not stop a reset others wait for.
        cx.spawn(async move |_, _| setter.set(call.await.map(drop)))
            .detach();
        once
    }

    /// Done once the window reset is; a stream opens only after it.
    pub fn when_ready(&mut self, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        let ready = self.ready(cx);
        cx.spawn(async move |_, _| ready.get().await.unwrap_or(Ok(())))
    }

    /// Calls `method` after the window reset. Dropping the task cancels the call.
    pub fn call<A, R>(
        &mut self,
        method: Method<(A,), R>,
        args: impl FnOnce(String) -> A + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<R, CallError>>
    where
        A: Serialize + 'static,
        R: DeserializeOwned + 'static,
    {
        let ready = self.ready(cx);
        let key = self.window_key.clone();
        cx.spawn(async move |_, cx| {
            if let Some(Err(error)) = ready.get().await {
                return Err(error);
            }
            cx.update(|cx| client::call(method, (args(key),), cx)).await
        })
    }

    /// Runs `call` once the repository `hold` keeps open is open, holding it until the answer.
    pub fn held<R: 'static>(
        &mut self,
        hold: &Rc<RepoHold>,
        call: impl FnOnce(&mut Self, &mut Context<Self>) -> Task<Result<R, CallError>> + 'static,
        cx: &mut Context<Self>,
    ) -> Task<Result<R, CallError>> {
        let (hold, opened) = (hold.clone(), hold.opened());
        cx.spawn(async move |this, cx| {
            let gone = || CallError::Encode("the window closed".into());
            opened.await.ok_or_else(gone)??;
            let answer = this.update(cx, call).map_err(|_| gone())?.await;
            drop(hold);
            answer
        })
    }

    /// Takes a hold on `path`, opening the repository when nobody holds it.
    pub fn hold(&mut self, path: &str, cx: &mut Context<Self>) -> RepoHold {
        // An open that found no repository leaves no entry to share: the next hold tries again.
        let nothing = self
            .holds
            .get(path)
            .and_then(|entry| entry.opened.peek())
            .is_some_and(|opened| opened.as_ref().map_or(true, |o| repo_id(o).is_none()));
        if nothing {
            self.holds.remove(path);
        }
        if !self.holds.contains_key(path) {
            let entry = self.open(path, cx);
            self.holds.insert(path.to_owned(), entry);
        }
        let entry = &mut self.holds.get_mut(path).unwrap_or_else(|| unreachable!());
        entry.count += 1;
        RepoHold {
            path: path.to_owned(),
            generation: entry.generation,
            opened: entry.opened.clone(),
            released: self.released.clone(),
        }
    }

    fn turn(
        &mut self,
        path: &str,
    ) -> (
        Option<async_channel::Receiver<()>>,
        async_channel::Sender<()>,
    ) {
        let (done, ended) = async_channel::bounded(1);
        (self.turns.insert(path.to_owned(), ended), done)
    }

    fn open(&mut self, path: &str, cx: &mut Context<Self>) -> Entry {
        self.generation += 1;
        let (setter, opened) = Once::new();
        let (before, done) = self.turn(path);
        let params = gitrpc::RepoOpenParams {
            path: path.to_owned(),
        };
        cx.spawn(async move |this, cx| {
            if let Some(before) = before {
                before.recv().await.ok();
            }
            let Ok(call) = this.update(cx, |this, cx| {
                this.call(
                    bridge::GIT_SERVICE_REPO_OPEN,
                    move |window_key| GitRepoOpenArgs { window_key, params },
                    cx,
                )
            }) else {
                return;
            };
            let answer = call.await.map(Rc::new);
            if let Err(error) = &answer {
                log::warn("repoHolds", "repo.open failed", Some(error));
            }
            setter.set(answer);
            this.update(cx, |_, cx| cx.notify()).ok();
            drop(done);
        })
        .detach();
        Entry {
            generation: self.generation,
            count: 0,
            opened,
        }
    }

    fn release(&mut self, path: String, generation: u64, cx: &mut Context<Self>) {
        let Some(entry) = self
            .holds
            .get_mut(&path)
            .filter(|entry| entry.generation == generation)
        else {
            return;
        };
        entry.count -= 1;
        if entry.count > 0 {
            return;
        }
        let Some(entry) = self.holds.remove(&path) else {
            return;
        };
        let (before, done) = self.turn(&path);
        cx.spawn(async move |this, cx| {
            if let Some(before) = before {
                before.recv().await.ok();
            }
            let Some(Ok(opened)) = entry.opened.get().await else {
                return;
            };
            let Some(repo_id) = repo_id(&opened).map(str::to_owned) else {
                return;
            };
            let params = gitrpc::RepoCloseParams { repo_id };
            let Ok(call) = this.update(cx, |this, cx| {
                this.call(
                    bridge::GIT_SERVICE_REPO_CLOSE,
                    move |window_key| GitRepoCloseArgs { window_key, params },
                    cx,
                )
            }) else {
                return;
            };
            if let Err(error) = call.await {
                log::warn("repoHolds", "repo.close failed", Some(&error));
            }
            drop(done);
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
