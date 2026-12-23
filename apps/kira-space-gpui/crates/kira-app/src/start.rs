//! Starts the Go backend that ships beside the app.

use std::sync::Arc;

use anyhow::Context as _;
use kira_backend::{Backend, HostCalls, StartOptions, start};

pub(crate) fn backend(version: &str, host: Arc<dyn HostCalls>) -> anyhow::Result<Arc<dyn Backend>> {
    let app = std::env::current_exe().context("cannot find the app's own path")?;
    let mut options = StartOptions::new(app.with_file_name("kira-backend"), version);
    options.host = Some(host);
    start(options).context("cannot start the backend")
}
