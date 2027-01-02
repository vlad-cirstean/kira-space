//! The program over a real data program that reads its storage key from a test file.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use kira_backend::fake::FakeHost;
use kira_backend::testkit::{Home, TestResult, data_program};
use kira_backend::{Backend, CallError, StartOptions};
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

/// Where the test data program keeps its one key.
pub(crate) fn key_file(home: &Home) -> PathBuf {
    home.root.join("key")
}

/// The app's start on `home`: the program, its data program and the shell `host`.
pub(crate) fn app(home: &Home, host: Arc<FakeHost>) -> TestResult<Arc<dyn Backend>> {
    let mut options = StartOptions::new("/usr/bin/env", "test");
    options.args = home.environment();
    let mut key = OsString::from("KIRA_TEST_KEY_FILE=");
    key.push(key_file(home));
    options.args.extend([
        key,
        program().into(),
        "--data-program".into(),
        data_program()?.into(),
    ]);
    options.host = Some(host);
    Ok(kira_backend::start(options)?)
}
