//! A registry whose events are collected.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_svc_terminal::args::Kind;
use kira_svc_terminal::backend::{Backend, OnData, Timings};
use kira_svc_terminal::hold::Delivery;
use kira_svc_terminal::registry::{Emit, Registry, Reserved};
use kira_svc_terminal::session::{End, Open, Session};
use tokio::time::{sleep, timeout};

pub(crate) const LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Default)]
pub(crate) struct Events(Arc<Mutex<Vec<Delivery>>>);

impl Events {
    fn emit(&self) -> Emit {
        let events = self.0.clone();
        Arc::new(move |delivery| events.lock().unwrap().push(delivery))
    }

    pub(crate) fn all(&self) -> Vec<Delivery> {
        self.0.lock().unwrap().clone()
    }

    pub(crate) fn text(&self) -> String {
        let bytes: Vec<u8> = self
            .all()
            .iter()
            .flat_map(|sent| sent.data.to_vec())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub(crate) fn exits(&self) -> Vec<i64> {
        let exits = self.all().into_iter().filter_map(|sent| sent.exit);
        exits.map(|exit| exit.code()).collect()
    }

    pub(crate) async fn until(&self, part: &str) {
        until(|| self.text().contains(part)).await;
    }
}

pub(crate) async fn until(cond: impl Fn() -> bool) {
    let waited = timeout(LIMIT, async {
        while !cond() {
            sleep(Duration::from_millis(5)).await;
        }
    });
    waited.await.expect("condition not met");
}

pub(crate) struct Fixture {
    pub(crate) registry: Registry,
    sink: Arc<Mutex<HashMap<String, Events>>>,
    pub(crate) home: tempfile::TempDir,
}

/// A registry whose events are collected per window.
pub(crate) fn fixture(timings: Timings) -> Fixture {
    let sink: Arc<Mutex<HashMap<String, Events>>> = Arc::default();
    let per_window = sink.clone();
    let emit: Emit = Arc::new(move |delivery: Delivery| {
        let events = per_window
            .lock()
            .unwrap()
            .entry(delivery.window.clone())
            .or_default()
            .clone();
        (events.emit())(delivery);
    });
    Fixture {
        registry: Registry::new(emit, timings),
        sink,
        home: tempfile::tempdir().unwrap(),
    }
}

impl Fixture {
    /// What `window` got so far.
    pub(crate) fn window(&self, window: &str) -> Events {
        let mut sink = self.sink.lock().unwrap();
        sink.entry(window.to_owned()).or_default().clone()
    }

    pub(crate) async fn start(
        &self,
        reserved: Reserved,
        backend: Arc<dyn Backend>,
        kind: Kind,
        slow: Duration,
    ) -> (Arc<Session>, End) {
        let open = open(&reserved, kind, self.home.path(), slow);
        reserved.start(backend, open).await.unwrap()
    }

    /// Opens `backend` as `id` in `window` and drives it on a task.
    pub(crate) async fn run(
        &self,
        id: &str,
        window: &str,
        backend: Arc<dyn Backend>,
        kind: Kind,
    ) -> Arc<Session> {
        let reserved = self.registry.reserve(id, window).unwrap();
        let (session, end) = self.start(reserved, backend, kind, Duration::ZERO).await;
        tokio::spawn(end);
        session
    }
}

/// Output goes straight to the outlet; `slow` is spent on every chunk.
pub(crate) fn open(reserved: &Reserved, kind: Kind, cwd: &Path, slow: Duration) -> Open {
    let (data, last) = (reserved.outlet(), reserved.outlet());
    let on_data: OnData = Box::new(move |bytes| {
        std::thread::sleep(slow);
        data.send(bytes, None);
    });
    Open {
        kind,
        cwd: PathBuf::from(cwd),
        track: None,
        on_data,
        on_end: None,
        finish: Box::new(move |exit| {
            last.send(bytes::Bytes::new(), Some(exit));
            Box::pin(std::future::ready(()))
        }),
    }
}
