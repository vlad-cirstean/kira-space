//! `Test`: what a flow test reads of the backend's insides.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_assembly::{Terminals, Upstream};
use kira_service::{BoxFuture, Registry, Service, ServiceError, codes};
use kira_svc_sandbox::testkit::Fake;
use kira_wire::{Json, Method};
use serde::{Deserialize, Serialize};

use crate::held_write::{HeldWrite, Hold};
use crate::test_sandbox;

const TERMINAL: Method<(TerminalArgs,), TerminalState> = Method::new("Test.Terminal");
const HOLD_WRITE: Method<(HoldWriteArgs,), HoldId> = Method::new("Test.HoldConfigSyncWrite");
const WAIT_WRITE: Method<(HoldId,), HeldPath> = Method::new("Test.WaitConfigSyncWrite");
const RELEASE: Method<(HoldId,), ()> = Method::new("Test.Release");
/// What this program's hold ids begin with; any other id is the data program's.
const HOLD_PREFIX: &str = "config-write-";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalArgs {
    terminal_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalState {
    window_key: String,
    found: bool,
    /// Base64.
    held: String,
}

#[derive(Deserialize, Serialize)]
struct HoldWriteArgs {
    n: u64,
}

#[derive(Deserialize, Serialize)]
struct HoldId {
    id: String,
}

#[derive(Deserialize, Serialize)]
struct HeldPath {
    path: String,
}

pub(crate) struct TestCalls {
    pub(crate) terminals: Terminals,
    /// `None` runs this machine's enforcer.
    pub(crate) sandbox: Option<Arc<Fake>>,
    write: Arc<HeldWrite>,
    upstream: Option<Upstream>,
    holds: Mutex<HashMap<String, Hold>>,
    made: AtomicU64,
}

fn refused(why: &str) -> ServiceError {
    ServiceError::new(codes::BAD_REQUEST, why)
}

impl TestCalls {
    pub(crate) fn new(
        terminals: Terminals,
        sandbox: Option<Arc<Fake>>,
        write: Arc<HeldWrite>,
        upstream: Option<Upstream>,
    ) -> Self {
        Self {
            terminals,
            sandbox,
            write,
            upstream,
            holds: Mutex::default(),
            made: AtomicU64::new(0),
        }
    }

    fn holds(&self) -> MutexGuard<'_, HashMap<String, Hold>> {
        self.holds.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn hold_write(&self, n: u64) -> Result<HoldId, ServiceError> {
        if n == 0 {
            return Err(refused("n counts writes from 1"));
        }
        let id = format!("{HOLD_PREFIX}{}", self.made.fetch_add(1, Ordering::Relaxed));
        self.holds().insert(id.clone(), self.write.arm(n));
        Ok(HoldId { id })
    }

    /// Answers once the held write was reached; ask once per hold.
    async fn wait_write(&self, id: &str) -> Result<HeldPath, ServiceError> {
        let reached = self
            .holds()
            .get_mut(id)
            .and_then(|hold| hold.reached.take());
        let reached = reached.ok_or_else(|| refused("no such write hold"))?;
        let path = reached
            .await
            .map_err(|_| refused("the write hold was released"))?;
        Ok(HeldPath { path })
    }

    async fn release(&self, id: String) -> Result<(), ServiceError> {
        if id.starts_with(HOLD_PREFIX) {
            if let Some(hold) = self.holds().remove(&id) {
                hold.release.send(()).ok();
            }
            return Ok(());
        }
        let upstream = self
            .upstream
            .as_ref()
            .ok_or_else(|| refused("there is no data program"))?;
        let args = Json::Array(vec![serde_json::json!({ "id": id })]);
        upstream
            .call(RELEASE.name(), args)
            .await
            .map(drop)
            .map_err(|error| refused(&error.to_string()))
    }
}

impl Service for TestCalls {
    fn name(&self) -> &'static str {
        "Test"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            TERMINAL,
            |this: Arc<Self>, _, (args,): (TerminalArgs,)| async move {
                let window = this.terminals.window_of(&args.terminal_id);
                Ok(TerminalState {
                    found: window.is_some(),
                    window_key: window.unwrap_or_default(),
                    held: STANDARD.encode(this.terminals.held_output(&args.terminal_id)),
                })
            },
        );
        test_sandbox::register(to);
        to.method(
            HOLD_WRITE,
            |this: Arc<Self>, _, (args,): (HoldWriteArgs,)| async move { this.hold_write(args.n) },
        );
        to.method(
            WAIT_WRITE,
            |this: Arc<Self>, _, (args,): (HoldId,)| async move { this.wait_write(&args.id).await },
        );
        to.method(
            RELEASE,
            |this: Arc<Self>, _, (args,): (HoldId,)| async move { this.release(args.id).await },
        );
    }

    /// Lets a held write go, so that nothing waits on it during the stop.
    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.holds().clear() })
    }
}
