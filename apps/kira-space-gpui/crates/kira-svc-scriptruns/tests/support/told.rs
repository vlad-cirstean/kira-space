use std::sync::{Mutex, PoisonError};

use kira_svc_scriptruns::seams::Told;
use kira_wire::scriptruns::{LogPush, Run};

/// Keeps what it heard, in order.
#[derive(Default)]
pub(crate) struct Recorder {
    pub(crate) changed: Mutex<Vec<Run>>,
    pub(crate) logs: Mutex<Vec<LogPush>>,
    /// The other calls, as `<call> <id>`.
    pub(crate) calls: Mutex<Vec<String>>,
}

impl Recorder {
    fn call(&self, call: &str, id: &str) {
        let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        calls.push(format!("{call} {id}"));
    }
}

impl Told for Recorder {
    fn changed(&self, run: &Run) {
        let mut changed = self.changed.lock().unwrap_or_else(PoisonError::into_inner);
        changed.push(run.clone());
    }

    fn log(&self, push: LogPush) {
        let mut logs = self.logs.lock().unwrap_or_else(PoisonError::into_inner);
        logs.push(push);
    }

    fn prompt_open(&self, run: &Run) {
        self.call("prompt_open", &run.id);
    }

    fn prompt_closed(&self, run_id: &str) {
        self.call("prompt_closed", run_id);
    }

    fn notify(&self, run: &Run) {
        self.call("notify", &run.id);
    }

    fn close_terminal(&self, terminal_id: &str) {
        self.call("close_terminal", terminal_id);
    }
}
