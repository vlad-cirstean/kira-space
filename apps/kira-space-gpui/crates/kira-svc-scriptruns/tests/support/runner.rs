use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::{self, BoxFuture};
use kira_svc_agents::spawn::{Exit, Reattachable, SpawnError};
use kira_svc_runner::launch::RunKind;
use kira_svc_scriptruns::seams::RunnerPlace;

pub(crate) struct FakeRunner {
    /// Every run gets this session: the test scripts its output and exit.
    pub(crate) session: Arc<dyn Reattachable>,
    pub(crate) ready: bool,
    pub(crate) port: Option<u16>,
    pub(crate) held: Vec<String>,
    /// The run ids given a session, then those dropped.
    pub(crate) placed: Mutex<Vec<String>>,
    pub(crate) dropped: Mutex<Vec<String>>,
}

impl FakeRunner {
    /// A runner that is up and keeps the sessions of `held`.
    pub(crate) fn up(session: Arc<dyn Reattachable>, held: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            session,
            ready: true,
            port: Some(1),
            held: held.iter().map(|id| (*id).to_owned()).collect(),
            placed: Mutex::default(),
            dropped: Mutex::default(),
        })
    }
}

impl RunnerPlace for FakeRunner {
    fn ready(&self) -> bool {
        self.ready
    }

    fn run(
        &self,
        run_id: &str,
        _kind: RunKind,
        _detach: Box<dyn Fn() -> bool + Send + Sync>,
        _on_gap: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<dyn Reattachable> {
        let mut placed = self.placed.lock().unwrap_or_else(PoisonError::into_inner);
        placed.push(run_id.to_owned());
        Arc::clone(&self.session)
    }

    fn mcp_port(&self) -> BoxFuture<'_, Option<u16>> {
        Box::pin(future::ready(self.port))
    }

    fn held(&self) -> BoxFuture<'_, Vec<String>> {
        Box::pin(future::ready(self.held.clone()))
    }

    fn drop_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, ()> {
        let mut dropped = self.dropped.lock().unwrap_or_else(PoisonError::into_inner);
        dropped.push(run_id.to_owned());
        Box::pin(future::ready(()))
    }
}

/// A child that ended well at once.
pub(crate) fn clean_exit<'a>() -> BoxFuture<'a, Result<Exit, SpawnError>> {
    Box::pin(future::ready(Ok(Exit {
        code: 0,
        signal: None,
        timed_out: false,
        cancelled: false,
        incomplete: false,
    })))
}
