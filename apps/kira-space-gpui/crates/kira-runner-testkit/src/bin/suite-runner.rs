//! The Rust `kira-runner` the suite runs: the shipped program's one call. Never linked into the
//! app.

#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    kira_runner::run(std::env::args_os(), "dev")
}
