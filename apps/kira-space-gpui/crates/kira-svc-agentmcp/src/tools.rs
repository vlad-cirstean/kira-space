//! What implements the tools, and what a call tells its implementer.
//!
//! A future of these traits is dropped when its grant is released or the client leaves, so an
//! implementer keeps its writes cancel-safe.

use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use futures_util::future::BoxFuture;
use rmcp::model::{ProgressNotificationParam, ProgressToken};
use rmcp::{Peer, RoleServer};

use crate::artifacts::TaskArtifacts;
use crate::create_task::{CreateTaskArgs, CreateTaskResult};
use crate::space::{
    CancelOperationResult, CommentReplyResult, FinishStepArgs, LaunchAgentArgs, LaunchAgentResult,
    Message, MessageResult, PrepareResult, StepEntry,
};

#[derive(Debug)]
pub enum ToolError {
    /// A failure the agent can act on, sent to it as written.
    Refused(String),
    /// Anything else: logged, and answered with a generic text.
    Failed(Box<dyn Error + Send + Sync>),
}

impl ToolError {
    pub fn refused(text: impl Into<String>) -> Self {
        Self::Refused(text.into())
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(text) => f.write_str(text),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

impl Error for ToolError {}

pub type ToolFuture<'a, T> = BoxFuture<'a, Result<T, ToolError>>;

/// The progress notifications of one tool call. Without a token of the client it does nothing.
#[derive(Clone, Default)]
pub struct Progress(Option<Arc<ProgressTarget>>);

struct ProgressTarget {
    peer: Peer<RoleServer>,
    token: ProgressToken,
    sent: AtomicU32,
}

impl Progress {
    pub(crate) fn new(peer: Peer<RoleServer>, token: Option<ProgressToken>) -> Self {
        Self(token.map(|token| {
            Arc::new(ProgressTarget {
                peer,
                token,
                sent: AtomicU32::new(0),
            })
        }))
    }

    /// Tells the caller how the call is going.
    pub async fn report(&self, message: impl Into<String>) {
        let Some(target) = &self.0 else {
            return;
        };
        let step = target.sent.fetch_add(1, Ordering::Relaxed) + 1;
        let param = ProgressNotificationParam::new(target.token.clone(), f64::from(step))
            .with_message(message.into());
        if target.peer.notify_progress(param).await.is_err() {
            tracing::debug!(
                scope = "ade",
                "agentmcp: progress notification not delivered"
            );
        }
    }
}

/// Who calls a tool: the task, and the run or stage it works for.
#[derive(Clone, Default)]
pub struct ToolContext {
    pub task_id: String,
    pub run_id: String,
    pub step_id: String,
    /// The Kira session record that made the call; empty when unknown.
    pub session_id: String,
    pub role: String,
    pub progress: Progress,
}

/// The `state` tool's work; every method acts on the caller's task only.
pub trait SpaceTools: Send + Sync {
    /// Records a `step.finish` on the task timeline. The reply ends with the step list.
    fn finish_step(&self, call: ToolContext, args: FinishStepArgs) -> ToolFuture<'_, String>;
    /// Records the step list; the reply is the canonical list, as are those of the moves below.
    fn set_steps(&self, call: ToolContext, steps: Vec<StepEntry>) -> ToolFuture<'_, String>;
    fn enter_step(&self, call: ToolContext, name: String) -> ToolFuture<'_, String>;
    fn goto_step(&self, call: ToolContext, to: String, reason: String) -> ToolFuture<'_, String>;
    /// The orchestrator's answer to a finished step: `accept`, `sendBack`, `skip` or
    /// `divergence`.
    fn decide_step(
        &self,
        call: ToolContext,
        name: String,
        decision: String,
        reason: String,
    ) -> ToolFuture<'_, String>;
    /// Records the workflow name as given; there is no lookup.
    fn pick_workflow(
        &self,
        call: ToolContext,
        workflow: String,
        reason: String,
    ) -> ToolFuture<'_, ()>;
    /// Sets the task's status, empty to clear it. A text over
    /// [`MAX_STATUS_CHARS`](crate::space::MAX_STATUS_CHARS) is refused.
    fn set_status(&self, call: ToolContext, text: String, reason: String) -> ToolFuture<'_, ()>;
    fn record_note(&self, call: ToolContext, text: String) -> ToolFuture<'_, ()>;
    /// Delivers to an idle recipient now, to a busy one at its turn end. An unknown recipient is
    /// refused with the names of the task's agents.
    fn send_message(&self, call: ToolContext, message: Message) -> ToolFuture<'_, MessageResult>;
    /// Replies under a review comment of the task and resolves it when asked and unchanged since
    /// the send.
    fn reply_comment(
        &self,
        call: ToolContext,
        id: String,
        text: String,
        resolve: bool,
    ) -> ToolFuture<'_, CommentReplyResult>;
    /// Starts a named agent session; a bad model or effort is refused with the valid values.
    fn launch_agent(
        &self,
        call: ToolContext,
        args: LaunchAgentArgs,
    ) -> ToolFuture<'_, LaunchAgentResult>;
    /// Another agent's state, handover and last message, cut to `limit` bytes.
    fn read_agent(&self, call: ToolContext, name: String, limit: usize) -> ToolFuture<'_, String>;
    /// Gives the task's repo rows (one when `repo` is set) a worktree and runs their prepare
    /// script, asking the user first where a script of someone else's branch would run.
    fn prepare_worktrees(&self, call: ToolContext, repo: String) -> ToolFuture<'_, PrepareResult>;
    /// A failing source is a gap of the list, not an error.
    fn list_artifacts(&self, call: ToolContext) -> ToolFuture<'_, TaskArtifacts>;
    /// An unknown or finished id is refused.
    fn cancel_operation(
        &self,
        call: ToolContext,
        op_id: String,
    ) -> ToolFuture<'_, CancelOperationResult>;
}

/// The tools only a top-level task's orchestrator has.
pub trait OrchestratorTools: Send + Sync {
    /// Blocks until the user answers or the call is dropped.
    fn spawn_task(
        &self,
        call: ToolContext,
        args: CreateTaskArgs,
    ) -> ToolFuture<'_, CreateTaskResult>;
}

/// One `tools/call`, for [`Options::on_call`](crate::Options). `args` is the arguments as JSON
/// text: it is content, never logged.
pub struct ToolCall {
    pub tool: String,
    pub run_id: String,
    pub task_id: String,
    /// Empty for a headless run.
    pub session_id: String,
    pub args: Vec<u8>,
}

/// Takes the verdict of a call: whether it is an error, and its joined text.
pub type Verdict = Box<dyn FnOnce(bool, &str) + Send>;

/// Runs before each tool call.
pub type OnCall = Box<dyn Fn(ToolCall) -> Verdict + Send + Sync>;
