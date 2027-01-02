//! The open terminals: their ids, their windows, their moves between windows and their closes.
//!
//! Lock order: the registry's lock, then one terminal's output lock. Neither is held over an await.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, Weak};

use bytes::Bytes;
use futures_util::future::{BoxFuture, join_all};
use kira_base::sync::lock;
use kira_wire::terminal::{AdoptResult, HoldResult};
use tokio::sync::watch;

use crate::args::Kind;
use crate::backend::{Backend, CloseCause, Exit, Size, Timings};
use crate::hold::{Delivery, Hold, MoveError};
use crate::session::{End, Open, Session};

/// Sends one event of the named terminal to its window. Called under the terminal's output lock,
/// which keeps the events of a terminal in order: it must not block or call back.
pub type Emit = Arc<dyn Fn(&str, Delivery) + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    Duplicate,
    /// The window or the registry closed during the open.
    Closed,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Duplicate => "terminal: session id already in use",
            Self::Closed => "terminal: window or registry closed during open",
        })
    }
}

impl std::error::Error for OpenError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSession {
    pub id: String,
    pub cwd: std::path::PathBuf,
}

enum Slot {
    /// An open in progress; `doomed` once its window closed.
    Reserved { window: String, doomed: bool },
    Open {
        window: String,
        session: Arc<Session>,
    },
}

#[derive(Default)]
struct State {
    closed: bool,
    slots: HashMap<String, Slot>,
    /// Apart from the slots: a terminal that ended while held keeps its output here.
    outlets: HashMap<String, Outlet>,
}

impl State {
    fn open(&self) -> impl Iterator<Item = (&str, &Arc<Session>)> {
        self.slots.values().filter_map(|slot| match slot {
            Slot::Open { window, session } => Some((window.as_str(), session)),
            Slot::Reserved { .. } => None,
        })
    }

    fn session(&self, id: &str) -> Option<&Arc<Session>> {
        match self.slots.get(id)? {
            Slot::Open { session, .. } => Some(session),
            Slot::Reserved { .. } => None,
        }
    }
}

struct Shared {
    state: Mutex<State>,
    emit: Emit,
    timings: Timings,
    changes: watch::Sender<u64>,
}

impl Shared {
    fn changed(&self, kind: Kind) {
        if kind == Kind::Agent {
            self.changes.send_modify(|count| *count += 1);
        }
    }

    fn remove(&self, session: &Arc<Session>) {
        {
            let mut state = lock(&self.state);
            match state.session(session.id()) {
                Some(held) if Arc::ptr_eq(held, session) => state.slots.remove(session.id()),
                _ => return,
            };
        }
        self.changed(session.kind());
    }
}

struct Line {
    id: String,
    hold: Mutex<Hold>,
    registry: Weak<Shared>,
    emit: Emit,
}

/// Where one terminal's output is put in. A clone is the same terminal's.
#[derive(Clone)]
pub struct Outlet(Arc<Line>);

impl Outlet {
    /// A finished batch, with the exit on the last one: sent to the window, or kept while held.
    pub fn send(&self, data: Bytes, exit: Option<Exit>) {
        let last = exit.is_some();
        let sent = {
            let mut hold = lock(&self.0.hold);
            let delivery = hold.take(data, exit);
            let sent = delivery.is_some();
            if let Some(delivery) = delivery {
                (self.0.emit)(&self.0.id, delivery);
            }
            sent
        };
        if last && sent {
            self.retire();
        }
    }

    /// Drops the entry of a terminal whose exit reached a window or nobody.
    fn retire(&self) {
        let Some(registry) = self.0.registry.upgrade() else {
            return;
        };
        let mut state = lock(&registry.state);
        if let Some(held) = state.outlets.get(&self.0.id)
            && Arc::ptr_eq(&held.0, &self.0)
        {
            state.outlets.remove(&self.0.id);
        }
    }
}

/// An id taken for an open in progress; dropped without [`Reserved::start`], it is free again.
pub struct Reserved {
    shared: Arc<Shared>,
    id: String,
    window: String,
    outlet: Outlet,
}

impl Reserved {
    /// Where the terminal's output goes, for `on_data` and `finish`.
    pub fn outlet(&self) -> Outlet {
        self.outlet.clone()
    }

    /// Registers the terminal. When its window or the registry closed meanwhile, the backend is
    /// stopped and ended here, and `Closed` is answered.
    pub async fn start(
        self,
        backend: Arc<dyn Backend>,
        open: Open,
    ) -> Result<(Arc<Session>, End), OpenError> {
        let shared = self.shared.clone();
        let session = Arc::new(Session::new(
            &self.id,
            open.kind,
            open.cwd,
            backend.clone(),
            shared.timings,
        ));
        let pump = backend.pump(open.on_data);
        let tracked = open
            .track
            .zip(backend.pid())
            .map(|(roots, pid)| roots.track(pid));
        let doomed = {
            let mut state = lock(&shared.state);
            let window_closed = matches!(
                state.slots.get(&self.id),
                Some(Slot::Reserved { doomed: true, .. })
            );
            if state.closed {
                Some(CloseCause::Quit)
            } else if window_closed {
                Some(CloseCause::Window)
            } else {
                let slot = Slot::Open {
                    window: self.window.clone(),
                    session: session.clone(),
                };
                state.slots.insert(self.id.clone(), slot);
                state.outlets.insert(self.id.clone(), self.outlet.clone());
                None
            }
        };
        if doomed.is_none() {
            shared.changed(open.kind);
        }
        let end = {
            let (shared, session) = (shared.clone(), session.clone());
            session
                .clone()
                .end(pump, open.on_end, open.finish, move || {
                    drop(tracked);
                    shared.remove(&session);
                })
        };
        match doomed {
            Some(cause) => {
                tokio::join!(end, session.close(cause));
                Err(OpenError::Closed)
            }
            None => Ok((session, end)),
        }
    }
}

impl Drop for Reserved {
    fn drop(&mut self) {
        let mut state = lock(&self.shared.state);
        if let Some(Slot::Reserved { .. }) = state.slots.get(&self.id) {
            state.slots.remove(&self.id);
        }
    }
}

#[derive(Clone)]
pub struct Registry {
    shared: Arc<Shared>,
}

impl Registry {
    pub fn new(emit: Emit, timings: Timings) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                emit,
                timings,
                changes: watch::Sender::new(0),
            }),
        }
    }

    /// Takes `id` for an open by `window`; `""` is no window yet. Two opens of one id never both
    /// start a child.
    pub fn reserve(&self, id: &str, window: &str) -> Result<Reserved, OpenError> {
        let mut state = lock(&self.shared.state);
        if state.closed {
            return Err(OpenError::Closed);
        }
        if state.slots.contains_key(id) {
            return Err(OpenError::Duplicate);
        }
        let slot = Slot::Reserved {
            window: window.to_owned(),
            doomed: false,
        };
        state.slots.insert(id.to_owned(), slot);
        Ok(Reserved {
            shared: self.shared.clone(),
            id: id.to_owned(),
            window: window.to_owned(),
            outlet: Outlet(Arc::new(Line {
                id: id.to_owned(),
                hold: Mutex::new(Hold::new(window)),
                registry: Arc::downgrade(&self.shared),
                emit: self.shared.emit.clone(),
            })),
        })
    }

    pub fn session(&self, id: &str) -> Option<Arc<Session>> {
        lock(&self.shared.state).session(id).cloned()
    }

    /// The window of a running terminal that is not being closed.
    pub fn window_of(&self, id: &str) -> Option<String> {
        match lock(&self.shared.state).slots.get(id)? {
            Slot::Open { window, session } if !session.is_closing() => Some(window.clone()),
            Slot::Open { .. } | Slot::Reserved { .. } => None,
        }
    }

    /// Nothing for an id with no running terminal, as for [`Registry::resize`] and
    /// [`Registry::close`].
    pub async fn write(&self, id: &str, data: Bytes) -> io::Result<()> {
        match self.session(id) {
            Some(session) => session.write(data).await,
            None => Ok(()),
        }
    }

    pub async fn resize(&self, id: &str, size: Size) -> io::Result<()> {
        match self.session(id) {
            Some(session) => session.resize(size).await,
            None => Ok(()),
        }
    }

    pub async fn close(&self, id: &str) {
        if let Some(session) = self.session(id) {
            session.close(CloseCause::User).await;
        }
    }

    /// Ends every terminal of `window`. At this call, and not when the future is first polled, an
    /// open of it in progress is refused its terminal and the running ones leave the window.
    pub fn close_window(&self, window: &str) -> BoxFuture<'static, ()> {
        let sessions: Vec<_> = {
            let mut state = lock(&self.shared.state);
            for slot in state.slots.values_mut() {
                if let Slot::Reserved { window: of, doomed } = slot
                    && of == window
                {
                    *doomed = true;
                }
            }
            state
                .open()
                .filter(|(of, _)| *of == window)
                .map(|(_, session)| session.clone())
                .inspect(|session| {
                    session.doom(CloseCause::Window);
                })
                .collect()
        };
        close_each(sessions, CloseCause::Window)
    }

    /// Ends every terminal. No open succeeds after this call.
    pub fn close_all(&self) -> BoxFuture<'static, ()> {
        let sessions: Vec<_> = {
            let mut state = lock(&self.shared.state);
            state.closed = true;
            state.open().map(|(_, session)| session.clone()).collect()
        };
        close_each(sessions, CloseCause::Quit)
    }

    /// Ends every agent terminal, as a quit that stops all work does.
    pub fn close_agents(&self) -> BoxFuture<'static, ()> {
        let sessions: Vec<_> = lock(&self.shared.state)
            .open()
            .filter(|(_, session)| session.kind() == Kind::Agent)
            .map(|(_, session)| session.clone())
            .collect();
        close_each(sessions, CloseCause::Quit)
    }

    /// Keeps `id`'s output until it is adopted or released. `live` false: nothing is held.
    pub fn hold(&self, id: &str) -> Result<HoldResult, MoveError> {
        let state = lock(&self.shared.state);
        let Some(outlet) = state.outlets.get(id) else {
            return Ok(HoldResult {
                end: 0,
                live: false,
            });
        };
        let end = lock(&outlet.0.hold).hold()?;
        Ok(HoldResult { end, live: true })
    }

    /// The output held for `id` now.
    pub fn held_output(&self, id: &str) -> Bytes {
        match self.outlet(id) {
            Some(outlet) => lock(&outlet.0.hold).output(),
            None => Bytes::new(),
        }
    }

    /// Gives `id` from window `from` to window `to`. False: unknown, or not `from`'s.
    pub fn reown(&self, id: &str, from: &str, to: &str) -> bool {
        let mut state = lock(&self.shared.state);
        let State { slots, outlets, .. } = &mut *state;
        let outlet = outlets.get(id);
        match slots.get_mut(id) {
            Some(Slot::Open { window, .. }) if window == from => {
                to.clone_into(window);
                if let Some(outlet) = outlet {
                    lock(&outlet.0.hold).reown(to);
                }
                true
            }
            Some(_) => false,
            // Ended while held: the exit still moves with the output.
            None => outlet.is_some_and(|outlet| lock(&outlet.0.hold).reown_ended(from, to)),
        }
    }

    /// Leaves the agent terminals of `window`, or those of them in `only`, waiting for a window
    /// with their output held; [`Registry::reown`] from `""` and [`Registry::adopt`] claim one.
    /// Answers the ids.
    pub fn unown(&self, window: &str, only: Option<&[String]>) -> Vec<String> {
        let mut ids: Vec<String> = lock(&self.shared.state)
            .open()
            .filter(|(of, session)| *of == window && session.kind() == Kind::Agent)
            .map(|(_, session)| session.id().to_owned())
            .filter(|id| only.is_none_or(|only| only.contains(id)))
            .collect();
        ids.sort();
        // A hold already in progress keeps its output.
        ids.retain(|id| {
            self.hold(id).ok().is_none_or(|held| held.live) && self.reown(id, window, "")
        });
        ids
    }

    /// Ends the hold of `id` in `window` and hands over what it kept.
    pub fn adopt(&self, id: &str, window: &str) -> Result<AdoptResult, MoveError> {
        let outlet = self.outlet(id).ok_or(MoveError::NotHeld)?;
        let adopted = lock(&outlet.0.hold).adopt(window)?;
        if adopted.exited {
            outlet.retire();
        }
        Ok(adopted)
    }

    /// Ends a hold in the window that held it and sends what it kept. Nothing when not held.
    pub fn release(&self, id: &str) {
        let Some(outlet) = self.outlet(id) else {
            return;
        };
        let last = {
            let mut hold = lock(&outlet.0.hold);
            let delivery = hold.release();
            let last = delivery.as_ref().is_some_and(|sent| sent.exit.is_some());
            if let Some(delivery) = delivery {
                (outlet.0.emit)(id, delivery);
            }
            last
        };
        if last {
            outlet.retire();
        }
    }

    /// Drops every hold that was to end in `window`, which is closed.
    pub fn forget_moves(&self, window: &str) {
        lock(&self.shared.state)
            .outlets
            .retain(|_, outlet| !lock(&outlet.0.hold).forget(window));
    }

    /// Counts up at each agent terminal that opens or ends. One reader takes a snapshot per
    /// change, so notices coalesce and never block an open.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.shared.changes.subscribe()
    }

    /// The running agent terminals, sorted by id.
    pub fn agents(&self) -> Vec<AgentSession> {
        let mut agents: Vec<AgentSession> = lock(&self.shared.state)
            .open()
            .filter(|(_, session)| session.kind() == Kind::Agent)
            .map(|(_, session)| AgentSession {
                id: session.id().to_owned(),
                cwd: session.cwd().clone(),
            })
            .collect();
        agents.sort_by(|a, b| a.id.cmp(&b.id));
        agents
    }

    fn outlet(&self, id: &str) -> Option<Outlet> {
        lock(&self.shared.state).outlets.get(id).cloned()
    }
}

fn close_each(sessions: Vec<Arc<Session>>, cause: CloseCause) -> BoxFuture<'static, ()> {
    Box::pin(async move {
        join_all(sessions.iter().map(|session| session.close(cause))).await;
    })
}
