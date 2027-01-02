//! The Rust backend on stdin and stdout, for the flow harness. Never packaged: it takes what a test
//! sets and serves calls of its own.
//!
//! `kira-headless [--restarted] [--data-program <path>] [--app-version <version>]`, or `--version`.
//! Without a data program the data services answer that there is none; with one, it holds the
//! storage key unless the options document says otherwise, and a lost one is started again as the
//! app does it. SIGTERM, SIGINT and end of input stop it cleanly; SIGQUIT prints what runs.
//!
//! `kira-headless upgrade --home <folder> [--app-version <version>]` only backs the home up and
//! upgrades it.

mod late_host;
mod options;
mod rust_test;
mod upgrade;

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use kira_assembly::{Doors, KeyPlace, Keyring, OpenError, Options, Seams};
use kira_backend::StartOptions;
use kira_backend::relay::{Policy, Relay};
use kira_base::path::space_home;
use kira_service::{Clock, Running, SystemClock, Upstream, log};
use signal_hook::consts::{SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::late_host::LateHost;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
struct Args {
    version: bool,
    data_program: Option<PathBuf>,
    /// The version this run says it is, so that a test can upgrade a home from one to another.
    app_version: Option<String>,
}

impl Args {
    fn parse(mut from: impl Iterator<Item = OsString>) -> Result<Self, String> {
        let mut args = Self::default();
        while let Some(arg) = from.next() {
            match arg.to_str() {
                Some("--version") => args.version = true,
                // The harness says so to every backend; nothing here depends on it.
                Some("--restarted") => {}
                Some("--data-program") => {
                    let path = from.next().ok_or("--data-program wants a path")?;
                    args.data_program = Some(path.into());
                }
                Some("--app-version") => args.app_version = Some(app_version(from.next())?),
                _ => return Err(format!("unknown argument {}", arg.to_string_lossy())),
            }
        }
        Ok(args)
    }
}

pub(crate) fn app_version(given: Option<OsString>) -> Result<String, String> {
    given
        .and_then(|version| version.into_string().ok())
        .ok_or_else(|| "--app-version wants a version".to_owned())
}

/// The data program behind a relay, as the app holds it.
fn data_program(program: PathBuf, version: String, doors: &Doors) -> Result<Upstream, String> {
    let doors = doors.clone();
    let start = move || {
        let mut options = StartOptions::new(program.clone(), version.clone());
        options.doors = Some(Arc::new(doors.clone()));
        kira_backend::start(options)
    };
    let first = start().map_err(|error| error.to_string())?;
    // Nothing asks it to exit: every end but ours is a crash.
    let exiting = Arc::new(AtomicBool::new(false));
    let relay =
        Relay::new(first, exiting, Policy::default(), start).map_err(|error| error.to_string())?;
    Ok(Upstream::new(Arc::new(relay)))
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

fn run(args: Args) -> Result<(), (u8, String)> {
    let failed = |why: String| (1, why);
    let (input, output) = reserve_stdio().map_err(|error| failed(format!("stdio: {error}")))?;
    let document = options::read().map_err(|why| (2, why))?;
    // Before anything slow, so that no signal is lost.
    let mut signals = Signals::new([SIGTERM, SIGINT, SIGQUIT])
        .map_err(|error| failed(format!("signals: {error}")))?;
    let home = space_home().ok_or_else(|| failed("no home folder".into()))?;
    kira_assembly::ensure_layout(&home).map_err(|error| failed(error.to_string()))?;
    let logs = home.join("logs");
    log::init(log::Target::Daily(logs.clone()), false)
        .map_err(|error| failed(format!("log: {error}")))?;
    log::hook_panics();
    log::sweep(&logs, SystemClock.now().timestamp());

    let seams = Seams {
        upgraded: upgrade::stop_after(&document.upgrade),
        keyring: match document.secrets.as_str() {
            "insecure" => KeyPlace::Fixed(Keyring::insecure(true)),
            "unavailable" => KeyPlace::Fixed(Keyring::insecure(false)),
            // As the app: the data program holds the key.
            _ if args.data_program.is_some() => KeyPlace::Program,
            _ => KeyPlace::System,
        },
        ..Seams::default()
    };
    let version = args.app_version.unwrap_or_else(|| VERSION.to_owned());
    let opened = match kira_assembly::open(&home, &version, &seams) {
        Ok(opened) => opened,
        Err(held @ OpenError::Held) => {
            tracing::info!(scope = "startup", "{held}");
            return Ok(());
        }
        Err(error) => return Err(failed(error.to_string())),
    };

    let doors = Doors::default();
    let upstream = match args.data_program {
        None => None,
        Some(program) => Some(data_program(program, version.clone(), &doors).map_err(failed)?),
    };
    let running = Running::default();
    // Made before the services and seams, which are built before serving begins.
    let host = LateHost::default();
    let backend = kira_assembly::start(Options {
        upstream,
        doors,
        seams,
        services: vec![Arc::new(rust_test::RustTest { host: host.clone() })],
        running: running.clone(),
        ..Options::new(opened)
    })
    .map_err(|error| failed(error.to_string()))?;
    let served = kira_backend::serve(backend.clone(), input, output, &version)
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
    let mut given = std::env::args_os().skip(1).peekable();
    if given.peek().is_some_and(|arg| arg == "upgrade") {
        return upgrade::command(given.skip(1));
    }
    let args = match Args::parse(given) {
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
    exit(run(args))
}

fn exit(ran: Result<(), (u8, String)>) -> ExitCode {
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, why)) => {
            eprintln!("{why}");
            ExitCode::from(code)
        }
    }
}
