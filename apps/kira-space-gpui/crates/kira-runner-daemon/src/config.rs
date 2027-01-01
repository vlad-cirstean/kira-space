//! What a daemon is told at start, and the environment its children get.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kira_base::clock::{Clock, SystemClock};
use kira_process::user_env::UserEnv;
use kira_process::{Env, own_env};
use kira_runner_client::daemon::STATE_ENV;
use kira_runner_journal::SessionOptions;
use kira_runner_proto::message::HostInfo;
use tokio_util::sync::CancellationToken;

/// `1` turns the `Debug` request on.
const DEBUG_ENV: &str = "KIRA_RUNNER_DEBUG";

/// Decides on the user id of a connecting process.
pub type PeerAllowed = Arc<dyn Fn(u32) -> bool + Send + Sync>;

/// Everything but `state` and `version` has a default; tests change fields after [`Config::new`].
/// No `Debug`: the environment may hold secrets.
#[derive(Clone)]
pub struct Config {
    /// The state folder: lock, sockets, `state.json`, log, journals.
    pub state: PathBuf,
    /// Sent in the handshake.
    pub version: String,
    pub host: HostInfo,
    /// The daemon's own user id by default.
    pub peer_allowed: PeerAllowed,
    /// With no live session and no client for this long, the daemon exits.
    pub idle_timeout: Duration,
    /// How long a decision hook waits for the desktop when its request names no time.
    pub decision_timeout: Duration,
    /// How long a routed operation may run on the desktop.
    pub op_timeout: Duration,
    /// How long output of an exited child may stay silent but open before it is cut.
    pub drain_grace: Duration,
    /// The pause between group commits of a journal.
    pub flush_gap: Duration,
    /// The bound of the in-memory tail of one session, and so of the repaint window.
    pub tail_bytes: usize,
    /// For every session journal. `sync_interval` and `on_pause` are the manager's.
    pub journal: SessionOptions,
    /// The environment of the daemon itself.
    pub env: Env,
    /// Whether the login shell is asked for its toolchain variables.
    pub probe_shell: bool,
    pub clock: Arc<dyn Clock>,
    /// Whether the `Debug` request answers.
    pub debug: bool,
}

impl Config {
    /// The defaults of a released daemon.
    pub fn new(state: PathBuf, version: String) -> Self {
        let debug = std::env::var_os(DEBUG_ENV).is_some_and(|value| value == "1");
        let uid = rustix::process::getuid().as_raw();
        Self {
            state,
            version,
            host: host(uid),
            peer_allowed: Arc::new(move |peer| peer == uid),
            idle_timeout: Duration::from_secs(10 * 60),
            decision_timeout: Duration::from_secs(60),
            op_timeout: Duration::from_secs(30 * 60),
            drain_grace: Duration::from_secs(2),
            flush_gap: Duration::from_millis(10),
            tail_bytes: 1 << 20,
            journal: SessionOptions::default(),
            env: own_env(),
            probe_shell: true,
            clock: Arc::new(SystemClock),
            debug,
        }
    }
}

/// The names are Go's `GOOS` and `GOARCH`: the desktop picks a binary by them.
fn host(uid: u32) -> HostInfo {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    HostInfo {
        os: os.to_owned(),
        arch: arch.to_owned(),
        uid: i64::from(uid),
        home: std::env::var_os("HOME")
            .map(|home| home.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

/// The environment of every child the daemon starts: sessions, git and pack services.
pub struct ChildEnv {
    user: UserEnv,
    state: PathBuf,
}

impl ChildEnv {
    /// `stop` ends a running probe of the login shell.
    pub fn new(config: &Config, stop: CancellationToken) -> Self {
        Self {
            user: UserEnv::new(config.env.clone(), config.probe_shell, stop),
            state: config.state.clone(),
        }
    }

    /// The user's environment, for a child that brings none. Waits for the probe.
    pub async fn get(&self) -> Env {
        self.stamp(self.user.env().await)
    }

    /// Names the daemon's state folder in `env`, so that `kira-git` and `pack-bridge` dial this
    /// daemon also when its folder is not the default one. Every child's environment passes here.
    pub fn stamp(&self, mut env: Env) -> Env {
        env.retain(|(key, _)| key != STATE_ENV);
        env.push((STATE_ENV.into(), self.state.clone().into()));
        env
    }
}
