//! Starting the program and asking it.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use kira_backend::{Backend, CallError};
use kira_wire::Json;

/// Read at run time: `cargo check` sets no path at compile time.
pub(crate) fn program() -> String {
    std::env::var("CARGO_BIN_EXE_kira-headless").unwrap()
}

pub(crate) fn within<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(run()));
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

pub(crate) fn ask(backend: &Arc<dyn Backend>, method: &str, args: Json) -> Result<Json, CallError> {
    let call = backend.call_raw(method, args);
    within(move || call.wait_blocking())
}
