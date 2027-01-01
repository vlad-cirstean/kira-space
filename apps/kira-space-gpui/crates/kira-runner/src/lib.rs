//! The runner program: its commands, over the daemon and the client.

#![forbid(unsafe_code)]

mod args;
mod bridge;
pub mod daemon;
mod gitbridge;
mod home;
mod idle;
mod kira_git;
mod list;
mod signals;
mod stdio;
mod stop;

use std::ffi::OsString;
use std::io;
use std::process::ExitCode;

use kira_runner_daemon::runtime;

use crate::args::Command;

const USAGE: &str = "usage: kira-runner daemon --state <dir> [--idle <duration>] | \
    --stdio [--state <dir>] | idle | list [--home <dir>] | \
    stop [--home <dir>] [--grace <duration>] \
    [--below <version> [--programs <dir>]] | version";
const FAILED: u8 = 1;
const USAGE_CODE: u8 = 2;

/// One line on a stream. A closed one must not turn the exit code into a panic.
fn say(to: &mut dyn io::Write, line: impl std::fmt::Display) {
    writeln!(to, "{line}").ok();
}

fn complain(line: impl std::fmt::Display) {
    say(&mut io::stderr(), line);
}

/// Runs the command of `args`, argument zero included. `version` is this build's.
pub fn run(args: impl IntoIterator<Item = OsString>, version: &str) -> ExitCode {
    let command = args::parse(args.into_iter().collect());
    match command {
        Command::Usage(line) => {
            complain(line);
            return USAGE_CODE.into();
        }
        Command::Version => {
            say(&mut io::stdout(), version);
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let runtime = match runtime::build() {
        Ok(runtime) => runtime,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            return FAILED.into();
        }
    };
    let code = runtime.block_on(async {
        match command {
            Command::Stdio { state } => stdio::run(state, version).await,
            Command::Idle => idle::run().await,
            Command::List { home } => list::run(home).await,
            Command::Stop { home, grace, below } => stop::run(home, grace, below).await,
            Command::PackBridge { service, repo } => bridge::run(&service, &repo, version).await,
            Command::GitBridge {
                host,
                service,
                repo,
            } => gitbridge::run(host, service, repo).await,
            Command::KiraGit(args) => kira_git::run(args, version).await,
            Command::Daemon { state, idle } => {
                daemon::run(daemon::Args { state, idle }, version).await
            }
            Command::Usage(_) | Command::Version => USAGE_CODE,
        }
    });
    // A blocked read of standard input must not hold the exit.
    runtime.shutdown_background();
    code.into()
}
