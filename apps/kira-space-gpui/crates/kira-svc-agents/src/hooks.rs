//! The hooks of an interactive launch: what a provider with a session-event listener puts on disk
//! and into the launch. A provider opens and writes nothing here.

use std::path::PathBuf;

use kira_runner_proto::hook_fallback::is_decision_event;
use kira_wire::harness::EventKind;

use crate::error::AgentError;
use crate::provider::{HookCodec, HookEvent};

/// What the shim or plugin of every provider reads: where it posts, with which token, as whom.
pub const SOCKET_ENV: &str = "KIRA_AGENT_HOOK_SOCKET";
pub const TOKEN_ENV: &str = "KIRA_AGENT_HOOK_TOKEN";
pub const TERMINAL_ENV: &str = "KIRA_TERMINAL_ID";

/// A provider with a session-event listener; without the role its sessions report no activity.
pub trait HookHost: HookCodec {
    /// The largest event body the endpoint takes.
    fn body_limit(&self) -> usize;
    /// The files that stand for all launches, written once the endpoint listens.
    fn files(&self, paths: &HookPaths) -> Result<Vec<HookFile>, AgentError>;
    /// The name in [`HookPaths::dir`] of the file the status shows.
    fn settings_file(&self) -> &'static str;
    /// Whether running agents read the files after the app is gone, so they stay in a folder that
    /// outlives it.
    fn outlives_app(&self) -> bool {
        false
    }
    /// Whether [`HookHost::compose`] takes [`HookLaunch::config`] into account.
    fn merges_config(&self) -> bool {
        false
    }
    /// One launch with its hooks.
    fn compose(&self, launch: &HookLaunch, paths: &HookPaths) -> Result<Composed, AgentError>;
    /// Whether the file `name` of [`HookPaths::dir`] belongs to one terminal that is not in `keep`.
    fn is_stale(&self, _name: &str, _keep: &[String]) -> bool {
        false
    }
}

/// Where the endpoint of one provider is.
#[derive(Clone, Debug)]
pub struct HookPaths {
    /// The folder of the generated files.
    pub dir: PathBuf,
    pub socket: PathBuf,
    /// `curl` on this machine, when it was found.
    pub curl: Option<PathBuf>,
}

/// A generated file.
#[derive(Clone)]
pub struct HookFile {
    /// Relative to [`HookPaths::dir`].
    pub name: String,
    pub mode: u32,
    pub data: Vec<u8>,
}

/// One launch. No `Debug`: it holds the terminal's token.
#[derive(Clone)]
pub struct HookLaunch {
    pub terminal_id: String,
    pub token: String,
    pub command: String,
    /// Folders granted through the settings the hooks go into.
    pub add_dirs: Vec<PathBuf>,
    /// Whether the status line reports usage.
    pub status_line: bool,
    /// The settings document Kira already wrote for the launch.
    pub config: Option<Vec<u8>>,
}

/// A launch with its hooks. No `Debug`: the environment holds the token.
#[derive(Clone)]
pub struct Composed {
    /// Files of this launch alone.
    pub files: Vec<HookFile>,
    /// The new bytes of [`HookLaunch::config`], when the hooks went into it.
    pub config: Option<Vec<u8>>,
    pub command: String,
    pub env: Vec<(String, String)>,
}

/// Whether the agent can take something back from `event`: a main-session turn end, the start of a
/// new, cleared or compacted session, or a read request.
pub fn is_answerable(event: &HookEvent) -> bool {
    let data = &event.data;
    if !is_decision_event(&data.event.0) {
        return false;
    }
    if data.event == EventKind::STOP {
        data.agent_id.is_empty()
    } else if data.event == EventKind::SESSION_START {
        matches!(data.source.as_str(), "compact" | "startup" | "clear")
    } else {
        true
    }
}
