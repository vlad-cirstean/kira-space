//! For tests of services that show notes or ask about windows: fake windows, and a fake host on
//! the backend that keeps what the note lane sent, in order.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use kira_backend::Backend;
use kira_backend::fake::FakeHost;
use kira_base::clock::ManualClock;
use kira_base::sync::lock;
use kira_service::BoxFuture;
use kira_svc_settings::{SettingsService, testkit as settings};
use kira_wire::hostcall::{self, Empty, Notification};

use crate::{Notes, Router, Windows};

const WAIT: Duration = Duration::from_secs(5);
const MARK: &str = "mark";

/// A router over fake windows, a fresh settings service and a clock the test moves. The settings
/// service and a `PromptsService` of the router still have to start on a backend.
pub struct Rig {
    pub settings: Arc<SettingsService>,
    pub screen: Arc<Screen>,
    pub notes: Arc<Notes>,
    pub clock: Arc<ManualClock>,
    pub router: Arc<Router>,
}

/// # Errors
///
/// When the settings database does not build.
pub fn rig() -> Result<Rig, Box<dyn Error>> {
    let settings = settings::fresh()?;
    let screen = Arc::new(Screen::default());
    let clock = ManualClock::new();
    let notes = Notes::new(clock.clone());
    let router = Router::new(
        screen.clone(),
        notes.clone(),
        settings.clone(),
        clock.clone(),
    );
    Ok(Rig {
        settings,
        screen,
        notes,
        clock,
        router,
    })
}

#[derive(Debug, PartialEq)]
pub enum Sent {
    Show(Notification),
    Clear(String),
}

pub struct Recorder {
    sent: mpsc::Receiver<Sent>,
}

impl Recorder {
    /// Serves the note calls of `backend`; the first note shown takes `slow`.
    pub fn serve(backend: &dyn Backend, slow: Duration) -> Self {
        let (to, sent) = mpsc::channel();
        let host = Arc::new(FakeHost::default());
        let shows = to.clone();
        let slow = Mutex::new(slow);
        host.on(hostcall::NOTIFY_SHOW, move |note| {
            let wait = std::mem::take(&mut *lock(&slow));
            thread::sleep(wait);
            // A test that ended takes nothing.
            shows.send(Sent::Show(note)).ok();
            Ok(Empty::default())
        });
        host.on(hostcall::NOTIFY_CLEAR, move |args| {
            to.send(Sent::Clear(args.id)).ok();
            Ok(Empty::default())
        });
        backend.serve_host(host);
        Self { sent }
    }

    /// What `notes` sent since the last call. A marker through the same lane ends the wait, so a
    /// lane that does not run gives nothing after a while.
    pub fn sent(&self, notes: &Notes) -> Vec<Sent> {
        notes.clear(MARK);
        std::iter::from_fn(|| self.sent.recv_timeout(WAIT).ok())
            .take_while(|sent| !matches!(sent, Sent::Clear(id) if id == MARK))
            .collect()
    }

    /// The notes shown since the last call.
    pub fn shown(&self, notes: &Notes) -> Vec<Notification> {
        self.sent(notes)
            .into_iter()
            .filter_map(|sent| match sent {
                Sent::Show(note) => Some(note),
                Sent::Clear(_) => None,
            })
            .collect()
    }
}

/// Windows by key with their order. `reopen` opens `reopened`, after `gate` when one is set.
#[derive(Default)]
pub struct Screen {
    open: Arc<Mutex<BTreeMap<String, i64>>>,
    pub focused: Mutex<String>,
    focus: Mutex<Vec<String>>,
    pub reopens: AtomicUsize,
    pub gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Screen {
    pub fn add(&self, key: &str, order: i64) {
        lock(&self.open).insert(key.to_owned(), order);
    }

    pub fn drop_window(&self, key: &str) {
        lock(&self.open).remove(key);
    }

    pub fn focus_of(&self) -> Vec<String> {
        lock(&self.focus).clone()
    }
}

impl Windows for Screen {
    fn registered(&self, key: &str) -> bool {
        lock(&self.open).contains_key(key)
    }

    fn main(&self) -> Option<String> {
        lock(&self.open)
            .iter()
            .min_by_key(|(key, order)| (**order, (*key).clone()))
            .map(|(key, _)| key.clone())
    }

    fn focused(&self, key: &str) -> bool {
        *lock(&self.focused) == key
    }

    fn focus(&self, key: &str) {
        lock(&self.focus).push(key.to_owned());
    }

    fn reopen(&self) -> BoxFuture<'static, Option<String>> {
        self.reopens.fetch_add(1, Ordering::SeqCst);
        let gate = lock(&self.gate).take();
        let open = self.open.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.recv_timeout(WAIT).ok();
            }
            lock(&open).insert("reopened".to_owned(), 0);
            Some("reopened".to_owned())
        })
    }
}
