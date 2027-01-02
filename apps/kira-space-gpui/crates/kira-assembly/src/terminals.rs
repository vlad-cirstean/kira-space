//! The terminals as the window service and a test program see them.

use std::sync::{Arc, OnceLock};

use kira_service::BoxFuture;
use kira_svc_tabs::MoveTerminals;
use kira_svc_terminal::TerminalService;
use kira_svc_window::{LiveWork, WindowClosed, Work, WorkKind};

/// The backend's terminals, filled when it is put together. Clones are one handle.
#[derive(Clone, Default)]
pub struct Terminals(Arc<OnceLock<Arc<TerminalService>>>);

impl Terminals {
    pub(crate) fn set(&self, service: Arc<TerminalService>) {
        // One backend per handle.
        self.0.set(service).ok();
    }

    /// The window of a running terminal.
    pub fn window_of(&self, id: &str) -> Option<String> {
        self.0.get()?.registry().window_of(id)
    }

    /// The output held for a terminal that moves between windows.
    pub fn held_output(&self, id: &str) -> Vec<u8> {
        let held = |service: &Arc<TerminalService>| service.registry().held_output(id).to_vec();
        self.0.get().map(held).unwrap_or_default()
    }
}

/// Takes a moved tab's terminal to its new window.
pub(crate) struct TerminalMoves(pub(crate) Arc<TerminalService>);

impl MoveTerminals for TerminalMoves {
    fn reown(&self, id: &str, from: &str, to: &str) -> bool {
        self.0.registry().reown(id, from, to)
    }
}

/// Ends the terminals of a closed window.
pub(crate) struct TerminalWindows(pub(crate) Arc<TerminalService>);

impl WindowClosed for TerminalWindows {
    fn window_closed(&self, key: &str) {
        self.0.window_closed(key);
    }
}

/// The agent terminals a quit would end. A shell is no work to ask about.
pub(crate) struct TerminalWork(pub(crate) Arc<TerminalService>);

impl LiveWork for TerminalWork {
    fn live(&self) -> BoxFuture<'static, Vec<Work>> {
        let agent = Work {
            kind: WorkKind::Agent,
            keepable: false,
        };
        let work = vec![agent; self.0.registry().agents().len()];
        Box::pin(std::future::ready(work))
    }

    fn stop_all(&self) -> BoxFuture<'static, ()> {
        self.0.registry().close_agents()
    }
}
