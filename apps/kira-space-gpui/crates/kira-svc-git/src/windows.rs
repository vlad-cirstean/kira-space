//! One [`Conn`] per window, from its first call to its close. A closed window is refused until it
//! is reset, so that a late call does not open a repository nobody will close.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use kira_base::sync;
use kira_service::{Emitter, ServiceError};
use kira_svc_gitcred::Relay;
use kira_svc_gitsession::{Conn, ConnEvent, Emit};
use kira_svc_oplog::{Origin, module, trigger};
use kira_wire::channels::{GIT_AUTO_FETCH_CHANGED, GIT_REPO_CHANGED};
use kira_wire::gitsession::{AutoFetchEvent, Event};

use crate::error::repo_not_open;

/// Who the log and a credential prompt name.
const NAME: &str = "Kira Space";

#[derive(Default)]
struct State {
    open: HashMap<String, Arc<Conn>>,
    closed: HashSet<String>,
}

pub struct GitWindows {
    relay: Arc<Relay>,
    events: OnceLock<Emitter>,
    state: Mutex<State>,
}

impl GitWindows {
    pub(crate) fn new(relay: Arc<Relay>) -> Self {
        Self {
            relay,
            events: OnceLock::new(),
            state: Mutex::default(),
        }
    }

    pub(crate) fn start(&self, events: Emitter) {
        self.events.set(events).ok();
    }

    /// The window's connection, made on its first use.
    ///
    /// # Errors
    ///
    /// `E_CONFLICT` once the window closed.
    pub fn of(&self, key: &str) -> Result<Arc<Conn>, ServiceError> {
        let mut state = sync::lock(&self.state);
        if state.closed.contains(key) {
            return Err(repo_not_open());
        }
        if let Some(conn) = state.open.get(key) {
            return Ok(conn.clone());
        }
        let conn = self.connect(key);
        state.open.insert(key.to_owned(), conn.clone());
        Ok(conn)
    }

    /// The connection there is: a stream of a closed window must not bring it back.
    pub fn lookup(&self, key: &str) -> Option<Arc<Conn>> {
        sync::lock(&self.state).open.get(key).cloned()
    }

    fn connect(&self, key: &str) -> Arc<Conn> {
        let origin = Origin {
            module: module::GIT.into(),
            trigger: trigger::USER.into(),
            label: NAME.into(),
            ..Origin::default()
        };
        let (events, window) = (self.events.get().cloned(), key.to_owned());
        let emit: Emit = Arc::new(move |event| {
            let Some(events) = &events else {
                return;
            };
            match event {
                ConnEvent::RepoChanged { repo_id, kind } => {
                    let kind = kind.as_str().to_owned();
                    events.emit_to(&window, GIT_REPO_CHANGED, Event { repo_id, kind });
                }
                ConnEvent::AutoFetch { repo_id, status } => {
                    let event = AutoFetchEvent {
                        repo_id,
                        auto_fetch: status,
                    };
                    events.emit_to(&window, GIT_AUTO_FETCH_CHANGED, event);
                }
            }
        });
        // The session names the repository on each prompt.
        let prompter = self.relay.prompter(key, NAME, "");
        // Quiet: a periodic `git fetch --prune` is a network write nobody asked for.
        Conn::new(origin, true, emit, Some(prompter))
    }

    fn take(&self, key: &str, closed: bool) -> Option<Arc<Conn>> {
        let mut state = sync::lock(&self.state);
        if closed {
            state.closed.insert(key.to_owned());
        } else {
            state.closed.remove(key);
        }
        state.open.remove(key)
    }

    /// The window is gone: its streams end, its prompts are withdrawn and its repositories let go.
    pub async fn close(&self, key: &str) {
        if let Some(conn) = self.take(key, true) {
            conn.close().await;
        }
    }

    /// As [`GitWindows::close`], and the key may be used again: a window that reloaded.
    pub async fn reset(&self, key: &str) {
        if let Some(conn) = self.take(key, false) {
            conn.close().await;
        }
    }

    pub async fn close_all(&self) {
        let open = std::mem::take(&mut sync::lock(&self.state).open);
        for conn in open.into_values() {
            conn.close().await;
        }
    }
}
