//! The Rust backend put together: one line per service.

#![forbid(unsafe_code)]

// Declared ahead of the code, so that the lock file is settled. Each line goes with its first use.
use kira_backend as _;
use kira_service as _;
use kira_wire as _;
use tracing as _;
