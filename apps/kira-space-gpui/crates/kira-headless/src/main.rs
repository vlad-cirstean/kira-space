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

mod agents;
mod docker;
mod git;
mod held_write;
mod late_host;
mod options;
mod rust_test;
mod system;
mod test_calls;
mod test_sandbox;
mod upgrade;

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use kira_assembly::failure::{Cause, Install, classify};
use kira_assembly::{Doors, Enforcer, KeyPlace, Keyring, OpenError, Options, Seams, UpdateOptions};
use kira_base::path::space_home;
use kira_service::{Clock, Running, SystemClock, log};
use kira_svc_sandbox::testkit::Fake;
use signal_hook::consts::{SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::late_host::LateHost;

/// A development build, as the Go program names itself.
const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "-dev");

#[derive(Default)]
struct Args {
    version: bool,
    /// The client still shows the windows of a backend that ended.
    restarted: bool,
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
                Some("--restarted") => args.restarted = true,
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

/// The harness stands for the app: its process is what an install waits for.
fn update(given: &options::Update) -> UpdateOptions {
    let set = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    UpdateOptions {
        running: set(&given.running),
        index_url: set(&given.server),
        asset: set(&given.asset),
        script_url: set(&given.script),
        wait_pid: Some(std::os::unix::process::parent_id()),
    }
}

/// What the app writes to stderr for a home it cannot open.
fn report(error: &OpenError, version: &str, home: &Path) -> String {
    let install = Install { version, home };
    classify(&Cause::Open(error), &install).map_or_else(
        || error.to_string(),
        |failure| failure.report(&install, &SystemClock),
    )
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

    // Made before the services and seams, which are built before serving begins.
    let host = LateHost::default();
    let mut seams = Seams {
        upgraded: upgrade::stop_after(&document.upgrade),
        keyring: match document.secrets.as_str() {
            "insecure" => KeyPlace::Fixed(Keyring::insecure(true)),
            "unavailable" => KeyPlace::Fixed(Keyring::insecure(false)),
            // As the app: the data program holds the key.
            _ if args.data_program.is_some() => KeyPlace::Program,
            _ => KeyPlace::System,
        },
        docker: docker::options(&document.docker, &host),
        // A test program runs the login shell only when a test asks.
        probe_shell: document.user_env == "login",
        wayland: document.wayland,
        update: update(&document.update),
        agents: agents::seams(&document, &host),
        // A test runs a real git on any system.
        git: kira_assembly::host_locator(),
        ..Seams::default()
    };
    if document.host_seams.keep_awake {
        seams.keep_awake = system::keep_awake(&host);
    }
    if document.host_seams.os_auth {
        seams.os_auth = Arc::new(system::HostAuth(host.clone()));
    }
    let sandbox = (document.sandbox.mode == "fake").then(|| {
        let dir = PathBuf::from(&document.sandbox.dir);
        Arc::new(Fake::new(dir, !document.sandbox.enforced))
    });
    seams.sandbox = sandbox.clone().map(|fake| fake as Arc<dyn Enforcer>);
    let config_write = Arc::new(held_write::HeldWrite::default());
    seams.config_write = config_write.clone();
    let version = args.app_version.unwrap_or_else(|| VERSION.to_owned());
    let opened = match kira_assembly::open(&home, &version, &seams) {
        Ok(opened) => opened,
        Err(held @ OpenError::Held) => {
            tracing::info!(scope = "startup", "{held}");
            return Ok(());
        }
        Err(error) => return Err(failed(report(&error, &version, &home))),
    };

    let doors = Doors::default();
    let upstream = match args.data_program {
        None => None,
        Some(program) => Some(
            kira_assembly::data_program(program, version.clone(), &doors)
                .map_err(|error| failed(error.to_string()))?,
        ),
    };
    let running = Running::default();
    let git_credentials = kira_assembly::GitCredentials::default();
    let terminals = kira_assembly::Terminals::default();
    let tests = Arc::new(test_calls::TestCalls::new(
        terminals.clone(),
        sandbox,
        config_write,
        upstream.clone(),
    ));
    let backend = kira_assembly::start(Options {
        upstream,
        partly: &["Test"],
        doors,
        seams,
        services: vec![
            Arc::new(rust_test::RustTest {
                host: host.clone(),
                credentials: git_credentials.clone(),
            }),
            tests,
        ],
        running: running.clone(),
        git_credentials,
        terminals,
        restarted: args.restarted,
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
    if let Some(code) = kira_assembly::run_helper(std::env::args_os()) {
        return code;
    }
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
