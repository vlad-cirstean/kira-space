//! `kira-runner`, the daemon that owns agent processes, and its command line.

#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Stamped by the build.
const VERSION: &str = match option_env!("KIRA_APP_VERSION") {
    Some(version) => version,
    None => "dev",
};

fn main() -> ExitCode {
    kira_runner::run(std::env::args_os(), VERSION)
}
