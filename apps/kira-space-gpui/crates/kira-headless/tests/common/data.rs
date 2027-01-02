//! The program over a real data program that reads its storage key from a test file.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use kira_backend::fake::FakeHost;
use kira_backend::testkit::{Home, TestResult, data_program};
use kira_backend::{Backend, StartOptions};

use crate::common::program;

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
