//! The Rust backend on stdin and stdout, for the flow harness. Never packaged: it takes what a test
//! sets and serves calls of its own.
//!
//! `kira-headless [--restarted] [--data-program <path>]`, or `--version`. Without a data program
//! the data services answer that there is none. SIGTERM, SIGINT and end of input stop it cleanly;
//! SIGQUIT prints what runs.

mod late_host;
mod options;
mod rust_test;

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use kira_assembly::Options;
use kira_backend::StartOptions;
use kira_service::{Clock, Running, SystemClock, Upstream, log};
use signal_hook::consts::{SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::late_host::LateHost;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
struct Args {
    version: bool,
    /// Passed on to the data program.
    restarted: bool,
    data_program: Option<PathBuf>,
}

impl Args {
    fn parse(mut from: impl Iterator<Item = OsString>) -> Result<Self, String> {
        let mut args = Self::default();
        while let Some(arg) = from.next() {
            match arg.to_str() {
                Some("--version") => args.version = true,
                Some("--restarted") => args.restarted = true,
                Some("--data-program") => {
                    let path = from.next().ok_or("--data-program wants a path")?;
                    args.data_program = Some(path.into());
                }
                _ => return Err(format!("unknown argument {}", arg.to_string_lossy())),
            }
        }
        Ok(args)
    }
}

/// Keeps the real stdin and stdout for frames, on descriptors no child inherits, and points fd 0
/// at /dev/null and fd 1 at stderr: a stray write or child can then neither corrupt the stream nor
/// hold the pipe open.
fn reserve_stdio() -> io::Result<(File, File)> {
    let input = rustix::io::fcntl_dupfd_cloexec(rustix::stdio::stdin(), 3)?;
    let output = rustix::io::fcntl_dupfd_cloexec(rustix::stdio::stdout(), 3)?;
    rustix::stdio::dup2_stdin(File::open("/dev/null")?)?;
    rustix::stdio::dup2_stdout(rustix::stdio::stderr())?;
    Ok((input.into(), output.into()))
}

/// The folder of the day's log, under the app's home.
fn logs_dir() -> Option<PathBuf> {
    let home = std::env::var_os("KIRA_SPACE_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".kira-space")))?;
    Some(home.join("logs"))
}

fn run(args: Args) -> Result<(), (u8, String)> {
    let failed = |why: String| (1, why);
    let (input, output) = reserve_stdio().map_err(|error| failed(format!("stdio: {error}")))?;
    // Read for its refusals: no service takes a value from it yet.
    options::read().map_err(|why| (2, why))?;
    // Before anything slow, so that no signal is lost.
    let mut signals = Signals::new([SIGTERM, SIGINT, SIGQUIT])
        .map_err(|error| failed(format!("signals: {error}")))?;
    let logs = logs_dir().ok_or_else(|| failed("no home folder".into()))?;
    log::init(log::Target::Daily(logs.clone()), false)
        .map_err(|error| failed(format!("log: {error}")))?;
    log::hook_panics();
    log::sweep(&logs, SystemClock.now().timestamp());

    let upstream = match args.data_program {
        None => None,
        Some(program) => {
            let mut start = StartOptions::new(program, VERSION);
            if args.restarted {
                start.args.push("--restarted".into());
            }
            let program = kira_backend::start(start).map_err(|error| failed(error.to_string()))?;
            Some(Upstream::new(program))
        }
    };
    let running = Running::default();
    // Made before the services and seams, which are built before serving begins.
    let host = LateHost::default();
    let backend = kira_assembly::start(Options {
        upstream,
        services: vec![Arc::new(rust_test::RustTest { host: host.clone() })],
        running: running.clone(),
        ..Options::default()
    })
    .map_err(|error| failed(error.to_string()))?;
    let served = kira_backend::serve(backend.clone(), input, output, VERSION)
        .map_err(|error| failed(format!("serve: {error}")))?;
    host.bind(served.host());

    let stopped = backend.clone();
    std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            for signal in signals.forever() {
                if signal == SIGQUIT {
                    eprintln!("running: {}", running.names().join(", "));
                } else {
                    stopped.shutdown();
                }
            }
        })
        .map_err(|error| failed(format!("signals: {error}")))?;

    let served = served.wait();
    backend.shutdown();
    served.map_err(failed)
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(why) => {
            eprintln!("kira-headless: {why}");
            return ExitCode::from(2);
        }
    };
    if args.version {
        println!("{VERSION}");
        return ExitCode::SUCCESS;
    }
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, why)) => {
            eprintln!("{why}");
            ExitCode::from(code)
        }
    }
}
