//! Git: one-off runs, pack streams and ops routed to the desktop. Each run and pack stream opens
//! its own multiplexer stream, so a long one never blocks the control stream.

use serde::{Deserialize, Serialize};

use super::{Type, id};
use crate::wire::{is_zero, nil_list, shown};

// Pack services a `PackStream` may run.
pub const SERVICE_UPLOAD_PACK: &str = "git-upload-pack";
pub const SERVICE_RECEIVE_PACK: &str = "git-receive-pack";

// The `Serve` role of a desktop: the one link the runner opens streams to.
pub const ROLE_DESKTOP: &str = "desktop";

/// Limits of a `GitExec` answer; the frame holds both.
pub const MAX_GIT_STDOUT: usize = 640 << 10;
pub const MAX_GIT_STDERR: usize = 128 << 10;
/// The largest `stdin` a `GitExec` carries.
pub const MAX_GIT_STDIN: usize = 192 << 10;

// Ops `kira-git` asks the desktop for.
pub const OP_PUSH: &str = "push";
pub const OP_PULL: &str = "pull";
pub const OP_FETCH: &str = "fetch";

// Routed op states: waiting for the desktop, worked on, and the two ends.
pub const OP_QUEUED: &str = "queued";
pub const OP_RUNNING: &str = "running";
pub const OP_OK: &str = "done";
pub const OP_FAILED: &str = "failed";

/// `kira-git`'s exit code for a queued op (`EX_TEMPFAIL`).
pub const EXIT_TEMP_FAIL: i32 = 75;

/// Runs `git <args>` in `dir` on the runner host and answers one `GitResult` on the same stream.
/// `env` holds extra `GIT_*` variables. The runner adds no credentials.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GitExec {
    pub t: Type<{ id::GIT_EXEC }>,
    pub dir: String,
    #[serde(with = "nil_list")]
    pub args: Vec<String>,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub stdin: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub env: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub timeout_ms: i64,
}

// Arguments hold addresses and `-c` values.
shown!(GitExec { dir, timeout_ms } names { env } len { args, stdin });

/// Answers `GitExec`. Output past the limits is cut and `truncated` is set.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GitResult {
    pub t: Type<{ id::GIT_RESULT }>,
    pub code: i64,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub stdout: Vec<u8>,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub stderr: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub truncated: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub timed_out: bool,
}

shown!(GitResult { code, truncated, timed_out } len { stdout, stderr });

/// Turns its stream into the stdio of `git upload-pack <repo>` or `git receive-pack <repo>`. The
/// answer is `PackReady` or `Error`; after `PackReady` the stream carries raw pack bytes both ways,
/// with half-close. `protocol` is the client's `GIT_PROTOCOL`, empty for protocol v0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackStream {
    pub t: Type<{ id::PACK_STREAM }>,
    pub service: String,
    pub repo: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub protocol: String,
}

/// Accepts a `PackStream` or `BridgeOpen`; raw bytes follow.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackReady {
    pub t: Type<{ id::PACK_READY }>,
}

/// Sent by `kira-runner pack-bridge` on the runner host to its daemon, which opens a `PackStream`
/// to the desktop for `repo` and relays the bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BridgeOpen {
    pub t: Type<{ id::BRIDGE_OPEN }>,
    pub service: String,
    pub repo: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub protocol: String,
}

/// Announces the sender as `role`. The daemon opens its own streams only to the latest desktop
/// link.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Serve {
    pub t: Type<{ id::SERVE }>,
    #[serde(rename = "id")]
    pub req: u64,
    pub role: String,
}

/// Answers `Serve` once the daemon registered the link.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Served {
    pub t: Type<{ id::SERVED }>,
    #[serde(rename = "id")]
    pub req: u64,
}

/// One op that needs the user's credentials. `kira-git` sends it to its daemon on a new stream,
/// which answers `OpStep` frames and one `OpDone`, queueing it when no desktop is linked. `op_id`
/// is set by the daemon.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoutedOp {
    pub t: Type<{ id::ROUTED_OP }>,
    #[serde(rename = "id", skip_serializing_if = "is_zero")]
    pub op_id: u64,
    pub op: String,
    /// The desktop repository id: the host repo is `<repo>.git`.
    pub repo: String,
    /// The host worktree.
    pub dir: String,
    /// The host bare repository.
    pub git_dir: String,
    /// Empty for a fetch of every branch.
    #[serde(skip_serializing_if = "is_zero")]
    pub branch: String,
    /// The `kira-runner` path in the host.
    pub runner: String,
    /// Set on an op that waited in the queue.
    #[serde(skip_serializing_if = "is_zero")]
    pub replayed: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub queued_ms: i64,
}

/// One plain output line of a routed op.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpStep {
    pub t: Type<{ id::OP_STEP }>,
    pub line: String,
}

shown!(OpStep {} len { line });

/// Ends a routed op. `code` is the exit code `kira-git` returns; `queued` means it waits under
/// `op_id`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpDone {
    pub t: Type<{ id::OP_DONE }>,
    #[serde(rename = "id")]
    pub op_id: u64,
    pub code: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub queued: bool,
}

/// Asks the daemon for its queue and last results; the answer is an `OpList`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpStatus {
    pub t: Type<{ id::OP_STATUS }>,
}

/// One routed op as the daemon holds it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OpInfo {
    #[serde(rename = "id")]
    pub op_id: u64,
    pub op: String,
    pub repo: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub branch: String,
    pub state: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub code: i64,
    /// The last output lines.
    #[serde(skip_serializing_if = "is_zero")]
    pub lines: Vec<String>,
    pub created_ms: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub done_ms: i64,
}

shown!(OpInfo { op_id, op, repo, branch, state, code, created_ms, done_ms }
    len { lines });

/// Answers `OpStatus`, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpList {
    pub t: Type<{ id::OP_LIST }>,
    #[serde(with = "nil_list")]
    pub ops: Vec<OpInfo>,
}
