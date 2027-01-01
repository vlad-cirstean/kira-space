//! Which runner program a test runs, its options file and its control lines.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_process::own_env;
use kira_runner_proto::{Driver, Service, Stderr};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use crate::gobuild;

/// The variable naming the tree the Go programs are built from.
pub const REFERENCE_DIR: &str = gobuild::REFERENCE_DIR;

/// Picks the runner the suite runs: `go`, the default, or `rust`.
pub const SUITE_ENV: &str = "KIRA_RUNNER_SUITE";

/// The options file `suitepeer` reads from its state dir.
const OPTIONS_FILE: &str = "suite.json";
const STDERR_CAP: usize = 64 << 10;
const STOP_GRACE: Duration = Duration::from_secs(5);

/// A program the suite runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The reference's `kira-runner`, as released.
    Released,
    /// The daemon with the test knobs and `Debug`.
    SuitePeer,
    /// The stream multiplexer peer.
    MuxPeer,
}

impl Kind {
    fn build(self) -> (&'static str, &'static str, &'static OnceCell<PathBuf>) {
        static RELEASED: OnceCell<PathBuf> = OnceCell::const_new();
        static SUITE: OnceCell<PathBuf> = OnceCell::const_new();
        static MUX: OnceCell<PathBuf> = OnceCell::const_new();
        match self {
            Self::Released => (
                "go-kira-runner",
                "./apps/kira-space/cmd/kira-runner",
                &RELEASED,
            ),
            Self::SuitePeer => (
                "go-suitepeer",
                "./internal/runner/runnertest/suitepeer",
                &SUITE,
            ),
            Self::MuxPeer => ("go-muxpeer", "./internal/runner/runnertest/muxpeer", &MUX),
        }
    }
}

/// This package's program that stands in for `kind` when the suite runs on Rust. The multiplexer
/// peer stays Go.
fn rust_program(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Released => Some("suite-runner"),
        Kind::SuitePeer => Some("suitepeer"),
        Kind::MuxPeer => None,
    }
}

/// Whether [`SUITE_ENV`] asks for the Rust programs.
fn on_rust() -> io::Result<bool> {
    match std::env::var(SUITE_ENV).as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("" | "go") => Ok(false),
        Ok("rust") => Ok(true),
        _ => Err(io::Error::other(format!("{SUITE_ENV}: want go or rust"))),
    }
}

/// A binary of this package, which cargo built for its tests.
pub fn built(program: &str) -> io::Result<PathBuf> {
    let variable = format!("CARGO_BIN_EXE_{program}");
    std::env::var_os(&variable)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other(format!("{variable} is not set: no such program")))
}

/// The program of `kind`. A Go one is built once per test process beside the test binary; a Rust
/// one is this package's binary, which cargo built for its tests.
pub async fn runner(kind: Kind) -> io::Result<PathBuf> {
    if let Some(program) = rust_program(kind)
        && on_rust()?
    {
        return built(program);
    }
    let (name, package, cell) = kind.build();
    cell.get_or_try_init(|| async move {
        let exe = std::env::current_exe()?;
        let out = exe.with_file_name(name);
        gobuild::build(package, &out).await?;
        Ok(out)
    })
    .await
    .cloned()
}

/// Disk faults of the daemon's journal from its start.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct DiskFaults {
    pub seed: u64,
    pub tear: f64,
    pub sync: f64,
}

/// What `suitepeer` may be told; a zero field keeps the daemon's default.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerOptions {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    pub idle_ms: u64,
    pub drain_grace_ms: u64,
    pub op_timeout_ms: u64,
    pub segment: u64,
    pub retain: u64,
    pub retry_initial_ms: u64,
    pub retry_max_ms: u64,
    /// `base` (default) or `probe`, the login shell's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub env: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<DiskFaults>,
    pub debug: bool,
    pub control: bool,
    /// Variables [`Peer::start`] adds to the daemon's environment.
    #[serde(skip)]
    pub vars: Vec<(OsString, OsString)>,
}

impl PeerOptions {
    /// Writes the options file into `state`, for a daemon started there by the released command
    /// line, as the launcher does.
    pub fn write(&self, state: &Path) -> io::Result<()> {
        std::fs::create_dir_all(state)?;
        let text = serde_json::to_vec(self)?;
        std::fs::write(state.join(OPTIONS_FILE), text)
    }
}

/// Disk faults so far and hooks the daemon received.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub torn: u64,
    pub full: u64,
    pub sync_fail: u64,
    pub hooks: u64,
}

/// A `suitepeer` daemon under control: each method is one line on its stdin and one answer.
/// Dropping it ends its input, so the daemon closes; dropping the driver kills it.
pub struct Peer {
    process: BufReader<Service>,
    stderr: Arc<Mutex<Vec<u8>>>,
}

impl Peer {
    /// Starts the daemon on `state` with `options`, control on, and returns once it serves. The
    /// caller runs the driver for as long as it uses the daemon.
    pub async fn start(state: &Path, mut options: PeerOptions) -> io::Result<(Self, Driver)> {
        options.control = true;
        options.write(state)?;
        let program = runner(Kind::SuitePeer).await?;
        let argv: Vec<OsString> = vec![
            program.into(),
            "daemon".into(),
            "--state".into(),
            state.into(),
        ];
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&stderr);
        let sink: Stderr = Box::new(move |bytes| {
            let mut kept = lock(&sink);
            let take = bytes.len().min(STDERR_CAP.saturating_sub(kept.len()));
            kept.extend_from_slice(&bytes[..take]);
        });
        let mut env = own_env();
        env.append(&mut options.vars);
        let (service, mut driver) = Service::start(
            &CancellationToken::new(),
            argv,
            env,
            state,
            Some(sink),
            STOP_GRACE,
        )
        .await?;
        let mut peer = Self {
            process: BufReader::new(service),
            stderr,
        };
        // The daemon answers only once it listens.
        let ready = tokio::select! {
            biased;
            counts = peer.counts() => counts.map(drop),
            () = &mut driver => Err(peer.ended()),
        };
        ready?;
        Ok((peer, driver))
    }

    fn ended(&self) -> io::Error {
        io::Error::other(format!(
            "suitepeer ended: {}",
            String::from_utf8_lossy(&lock(&self.stderr)).trim()
        ))
    }

    async fn command(&mut self, line: &str) -> io::Result<serde_json::Value> {
        let input = self.process.get_mut();
        input.write_all(format!("{line}\n").as_bytes()).await?;
        input.flush().await?;
        let mut answer = String::new();
        if self.process.read_line(&mut answer).await? == 0 {
            return Err(self.ended());
        }
        let answer: serde_json::Value = serde_json::from_str(&answer)?;
        if let Some(error) = answer.get("error") {
            return Err(io::Error::other(format!("suitepeer {line}: {error}")));
        }
        Ok(answer)
    }

    /// Writes and syncs fail with these probabilities from now on.
    pub async fn chaos(&mut self, tear: f64, sync: f64) -> io::Result<()> {
        self.command(&format!("chaos {tear} {sync}"))
            .await
            .map(drop)
    }

    /// The disk fills after `bytes` more.
    pub async fn fill(&mut self, bytes: u64) -> io::Result<()> {
        self.command(&format!("fill {bytes}")).await.map(drop)
    }

    /// The disk has space again.
    pub async fn heal(&mut self) -> io::Result<()> {
        self.command("heal").await.map(drop)
    }

    /// Moves the daemon's clock, either way.
    pub async fn jump(&mut self, millis: i64) -> io::Result<()> {
        self.command(&format!("jump {millis}")).await.map(drop)
    }

    pub async fn counts(&mut self) -> io::Result<Counts> {
        let answer = self.command("counts").await?;
        Ok(serde_json::from_value(answer)?)
    }

    /// Ends the daemon's input and waits until it closed. The driver must be running.
    pub async fn close(mut self) -> io::Result<()> {
        self.process.get_mut().shutdown().await?;
        self.process.into_inner().wait().await
    }
}
