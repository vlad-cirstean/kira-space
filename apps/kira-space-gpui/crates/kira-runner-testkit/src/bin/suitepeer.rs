//! The runner daemon of the suite's cases that set a knob or read `Debug`. It takes the released
//! command line, reads its options from `<state>/suite.json`, and with `control` set obeys one
//! command per line on its input:
//!
//! ```text
//! chaos <tear> <sync>   writes and syncs fail with these probabilities
//! fill <bytes>          the disk fills after this many more bytes
//! heal                  the disk has space again
//! jump <ms>             the daemon's clock moves, either way
//! counts                disk faults so far and hooks received
//! ```
//!
//! Each command answers one JSON line. The end of the input closes the daemon. Never linked into
//! the app.

#![forbid(unsafe_code)]

use std::io::{self, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, ZonedDateTime};
use kira_base::clock::{Clock, SystemClock};
use kira_runner::daemon::{self, Args};
use kira_runner_client::daemon::LOG_FILE;
use kira_runner_daemon::config::Config;
use kira_runner_daemon::runtime;
use kira_runner_daemon::server::Server;
use kira_runner_testkit::disk::ChaosFs;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Registry;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};

/// `<state>/suite.json`. A zero field keeps the daemon's default.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    version: String,
    idle_ms: u64,
    drain_grace_ms: u64,
    op_timeout_ms: u64,
    segment: u64,
    retain: u64,
    retry_initial_ms: u64,
    retry_max_ms: u64,
    /// `base` (default) or `probe`, the login shell's.
    env: String,
    disk: Option<Disk>,
    debug: bool,
    control: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Disk {
    seed: u64,
    tear: f64,
    sync: f64,
}

/// The system's time, moved by what `jump` added up.
#[derive(Default)]
struct Shifted(AtomicI64);

impl Clock for Shifted {
    fn now(&self) -> ZonedDateTime {
        let now = SystemClock.now();
        let by = SignedDuration::from_millis(self.0.load(Ordering::Relaxed));
        now.checked_add(by).unwrap_or(now)
    }

    fn instant(&self) -> Instant {
        SystemClock.instant()
    }
}

/// Counts the daemon's "hook received" records.
struct HookCount(Arc<AtomicU64>);

#[derive(Default)]
struct Message(bool);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}") == "hook received";
        }
    }
}

impl<S: Subscriber> Layer<S> for HookCount {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut found = Message::default();
        event.record(&mut found);
        if found.0 {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// What the control lines act on.
struct Control {
    disk: ChaosFs,
    clock: Arc<Shifted>,
    hooks: Arc<AtomicU64>,
}

impl Control {
    fn obey(&self, line: &str) -> Result<Value, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("bad command {line:?}");
        let number = |word: &str| word.parse::<i64>().map_err(|_| bad());
        let share = |word: &str| word.parse::<f64>().map_err(|_| bad());
        match words.as_slice() {
            ["chaos", tear, sync] => self.disk.chaos(share(tear)?, share(sync)?),
            ["fill", bytes] => self.disk.fill_after(bytes.parse().map_err(|_| bad())?),
            ["heal"] => self.disk.heal(),
            ["jump", millis] => {
                self.clock.0.fetch_add(number(millis)?, Ordering::Relaxed);
            }
            ["counts"] => {
                let counts = self.disk.counts();
                return Ok(json!({
                    "torn": counts.torn,
                    "full": counts.full,
                    "syncFail": counts.sync_failed,
                    "hooks": self.hooks.load(Ordering::Relaxed),
                }));
            }
            _ => return Err(bad()),
        }
        Ok(json!({ "ok": true }))
    }

    /// Answers each line of the input until it ends.
    async fn serve(self) {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let answer = self
                .obey(&line)
                .unwrap_or_else(|why| json!({ "error": why }));
            let mut out = io::stdout().lock();
            if writeln!(out, "{answer}")
                .and_then(|()| out.flush())
                .is_err()
            {
                return;
            }
        }
    }
}

fn options(state: &Path) -> io::Result<Options> {
    match std::fs::read(state.join("suite.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Options::default()),
        Err(error) => Err(error),
    }
}

fn millis(value: u64, default: Duration) -> Duration {
    match value {
        0 => default,
        value => Duration::from_millis(value),
    }
}

/// The daemon's config, and what the control lines act on when the options ask for them.
fn configure(args: &Args, options: &Options) -> io::Result<(Config, Option<Control>)> {
    let version = match options.version.as_str() {
        "" => "chaos",
        version => version,
    };
    let mut config = Config::new(args.state.clone(), version.to_owned());
    config.idle_timeout = millis(options.idle_ms, args.idle.unwrap_or(config.idle_timeout));
    config.op_timeout = millis(options.op_timeout_ms, config.op_timeout);
    config.drain_grace = millis(options.drain_grace_ms, config.drain_grace);
    config.probe_shell = match options.env.as_str() {
        "" | "base" => false,
        "probe" => true,
        env => return Err(io::Error::other(format!("suite.json: env {env:?}"))),
    };
    config.debug |= options.debug;
    let journal = &mut config.journal;
    if options.segment != 0 {
        journal.segment_size = options.segment;
    }
    if options.retain != 0 {
        journal.output_retain = options.retain;
    }
    journal.retry_initial = millis(options.retry_initial_ms, journal.retry_initial);
    journal.retry_max = millis(options.retry_max_ms, journal.retry_max);
    if options.disk.is_none() && !options.control {
        return Ok((config, None));
    }
    let faults = options.disk.as_ref();
    let disk = ChaosFs::new(faults.map_or(0, |faults| faults.seed));
    if let Some(faults) = faults {
        disk.chaos(faults.tear, faults.sync);
    }
    journal.fs = Arc::new(disk.clone());
    if !options.control {
        return Ok((config, None));
    }
    let clock = Arc::new(Shifted::default());
    config.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let control = Control {
        disk,
        clock,
        hooks: Arc::default(),
    };
    Ok((config, Some(control)))
}

/// The released daemon's log; under control also the hook count, and debug lines.
fn log(state: &Path, control: Option<&Control>) -> io::Result<()> {
    let target = kira_log::Target::Rotating {
        path: state.join(LOG_FILE),
        max: kira_log::ROTATE_AT,
    };
    let Some(control) = control else {
        return kira_log::init(target, false);
    };
    kira_log::set_level("debug");
    let subscriber = Registry::default()
        .with(kira_log::layer(target, false)?)
        .with(HookCount(Arc::clone(&control.hooks)));
    tracing::subscriber::set_global_default(subscriber).map_err(io::Error::other)
}

async fn serve(args: Args) -> io::Result<()> {
    let options = options(&args.state)?;
    let Some(lock) = daemon::claim(&args)? else {
        return Ok(());
    };
    let (config, control) = configure(&args, &options)?;
    log(&args.state, control.as_ref())?;
    let server = Server::start(config, lock).await?;
    match control {
        Some(control) => daemon::serve(server, control.serve()).await,
        None => daemon::serve(server, std::future::pending()).await,
    }
}

fn main() -> ExitCode {
    let run = || -> io::Result<()> {
        let args = daemon::parse(std::env::args_os())
            .ok_or_else(|| io::Error::other("usage: suitepeer daemon --state <dir>"))?;
        let runtime = runtime::build()?;
        let served = runtime.block_on(serve(args));
        // A blocked read of the input must not hold the exit.
        runtime.shutdown_background();
        served
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Not through `eprintln!`: a closed stderr must not turn the status into a panic.
            writeln!(io::stderr(), "suitepeer: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
