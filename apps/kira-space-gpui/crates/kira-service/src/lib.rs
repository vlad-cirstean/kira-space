//! The base of the Rust backend: what every service is built on.

#![forbid(unsafe_code)]

// Declared ahead of the code, so that the lock file is settled. Each line goes with its first use.
use async_channel as _;
use futures_util as _;
use jiff as _;
use kira_backend as _;
use kira_wire as _;
use serde as _;
use serde_ignored as _;
use serde_json as _;
use tokio as _;
use tokio_util as _;
use tracing as _;
use tracing_subscriber as _;
