//! `Test`: what a flow test reads of the backend's insides.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_assembly::Terminals;
use kira_service::{Registry, Service};
use kira_svc_sandbox::testkit::Fake;
use kira_wire::Method;
use serde::{Deserialize, Serialize};

use crate::test_sandbox;

const TERMINAL: Method<(TerminalArgs,), TerminalState> = Method::new("Test.Terminal");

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

pub(crate) struct TestCalls {
    pub(crate) terminals: Terminals,
    /// `None` runs this machine's enforcer.
    pub(crate) sandbox: Option<Arc<Fake>>,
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
    }
}
