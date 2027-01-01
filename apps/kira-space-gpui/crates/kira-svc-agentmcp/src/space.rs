//! What the tools of a task's agent carry: their bounds and the values exchanged with the task
//! board.

use std::time::Duration;

use kira_svc_agents::mcp::McpTool;

use crate::reply::Item;

pub const SERVER_NAME: &str = "kira-space";

pub const FINISH_STEP: &str = "finish_step";
pub const STATE: &str = "state";
pub const CREATE_TASK: &str = "create_task";

/// Caps a handover, a draft and a `create_task` brief.
pub const MAX_HANDOVER_BYTES: usize = 16 << 10;
/// Caps a `message.send` text, an `agent.spawn` prompt and the owner's launch or send.
pub const MAX_MESSAGE_BYTES: usize = 32 << 10;
/// Caps a launch message once shell-quoted: it goes into one command line of at most 64 KiB, and
/// the rest of the line keeps the remaining 16 KiB.
pub const MAX_LAUNCH_QUOTED_BYTES: usize = 48 << 10;
/// How much of a last message `agent.read` returns unless told otherwise.
pub const DEFAULT_READ_BYTES: usize = 4 << 10;
/// Caps a `note.add` text, the size of a notes file.
pub const MAX_NOTE_BYTES: usize = 1 << 20;
/// The limit of a task's status, for the agent and the owner.
pub const MAX_STATUS_CHARS: usize = 20;
/// How long a finishing reply waits for the listing of artifacts.
pub const ARTIFACTS_TIMEOUT: Duration = Duration::from_secs(10);

/// A tool of this server, which a provider renders in its own names.
pub fn mcp_tool(tool: &str) -> McpTool {
    McpTool {
        server: SERVER_NAME.into(),
        tool: tool.into(),
    }
}

/// Whether a launch message stays under [`MAX_LAUNCH_QUOTED_BYTES`] quoted.
pub fn launch_message_fits(text: &str) -> bool {
    kira_process::shell::quote(text).len() <= MAX_LAUNCH_QUOTED_BYTES
}

/// The part of an agent on a task.
pub const ROLE_ORCHESTRATOR: &str = "orchestrator";
pub const ROLE_STEP: &str = "step";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepEntry {
    pub name: String,
    pub goal: String,
    pub on_fail: String,
    /// Empty, or one of `pending`, `partial`, `done`, `skipped`.
    pub state: String,
    pub reason: String,
    /// `None` keeps the entry's substeps, an empty list replaces them.
    pub steps: Option<Vec<StepEntry>>,
}

/// The recipients a message reached now and those waiting for a session to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageResult {
    pub delivered: Vec<String>,
    pub queued: Vec<String>,
    /// Says which of two recipients of one name got it.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub to: String,
    pub text: String,
    /// Asks a review of this branch when sent to the user.
    pub branch: String,
}

/// One `step.finish` for the timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishStepArgs {
    /// Empty means the caller's current step.
    pub name: String,
    pub outcome: StepOutcome,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Done,
    Failed,
    Skipped,
}

/// At most one of `repo` and `worktree`, neither is the caller's own worktree; an empty
/// `provider` is the caller's, an empty `model` or `effort` the provider's default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchAgentArgs {
    pub name: String,
    pub prompt: String,
    pub repo: String,
    pub worktree: String,
    pub provider: String,
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchAgentResult {
    pub name: String,
    pub provider: String,
    pub model: String,
    pub effort: String,
    pub worktree: String,
    /// What Kira could not check.
    pub note: String,
}

/// The state of a review comment after a reply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentReplyResult {
    pub resolved: bool,
    pub open: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrepareResult {
    pub items: Vec<Item>,
    pub next: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CancelOperationResult {
    pub op_id: String,
    pub kind: String,
    pub cancelled: bool,
}
