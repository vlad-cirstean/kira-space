//! What each action of the `state` tool does.

use std::sync::Arc;

use kira_agent_texts::registry::HEADLESS_FINISH_STEP_ACK;
use kira_agent_texts::registry::records::NoVars;
use kira_svc_agents::cut::MAX_REPLY_BYTES;
use rmcp::model::ContentBlock;

use crate::artifacts;
use crate::finish::{self, FinishArgs};
use crate::grants::{Core, Grant};
use crate::reply::{Item, Reply, Status};
use crate::space::{
    ARTIFACTS_TIMEOUT, DEFAULT_READ_BYTES, FinishStepArgs, LaunchAgentArgs,
    MAX_LAUNCH_QUOTED_BYTES, MAX_MESSAGE_BYTES, MAX_NOTE_BYTES, Message, ROLE_ORCHESTRATOR,
    StepOutcome, launch_message_fits,
};
use crate::state::{Decoded, Id, example_call, fix_of};
use crate::steps::{self, MAX_NAME_CHARS, MAX_REASON_CHARS, too_long};
use crate::tools::{SpaceTools, ToolContext, ToolError};

const MAX_WORKFLOW_CHARS: usize = 200;
const DECISIONS: [&str; 4] = ["accept", "sendBack", "skip", "divergence"];

/// A reply and the content blocks after it (the artifacts of a finish).
pub(crate) struct Outcome {
    pub(crate) reply: Reply,
    pub(crate) extra: Vec<ContentBlock>,
}

fn one(item: Item, next: &str) -> Outcome {
    Outcome {
        reply: Reply::new(vec![item], next),
        extra: Vec::new(),
    }
}

fn done(id: &str, message: impl Into<String>) -> Outcome {
    one(Item::new(id, Status::Done, message), "")
}

fn invalid(id: &str, message: impl Into<String>, fix: String) -> Outcome {
    let mut item = Item::new(id, Status::Invalid, message);
    item.fix = fix;
    one(item, "")
}

/// A refused argument of `action`, with an example call.
fn bad(action: &str, message: impl Into<String>) -> Outcome {
    invalid("call", message, fix_of(action, ""))
}

/// A refusal is the agent's to fix; anything else is Kira's fault.
fn fail(action: &str, id: &str, error: ToolError) -> Outcome {
    match error {
        ToolError::Refused(text) => invalid(id, text, example_call(action)),
        ToolError::Failed(error) => {
            tracing::warn!(scope = "ade", action, err = %error, "agentmcp: state action");
            one(
                Item::new(
                    id,
                    Status::Failed,
                    "Kira could not complete that. Try again, or ask the user.",
                ),
                "",
            )
        }
    }
}

fn name_of(field: &str, value: &str) -> Result<(), String> {
    let count = value.chars().count();
    if count == 0 || count > MAX_NAME_CHARS {
        return Err(format!("{field} needs 1 to {MAX_NAME_CHARS} characters."));
    }
    Ok(())
}

/// One `state` call on a grant with a task.
pub(crate) struct Run<'a> {
    pub(crate) core: &'a Core,
    pub(crate) grant: &'a Grant,
    pub(crate) space: &'a Arc<dyn SpaceTools>,
    pub(crate) cx: ToolContext,
    pub(crate) call: Decoded,
}

impl Run<'_> {
    pub(crate) async fn run(self) -> Outcome {
        match self.call.action.id {
            Id::OperationCancel => self.cancel_operation().await,
            Id::CommentReply => self.comment_reply().await,
            Id::AgentSpawn => self.spawn_agent().await,
            Id::WorktreePrepare => self.prepare_worktrees().await,
            Id::AgentRead => self.read_agent().await,
            Id::StepFinish => self.finish_step().await,
            Id::StepsSet
            | Id::StepEnter
            | Id::StepGoto
            | Id::StepDecide
            | Id::WorkflowPick
            | Id::StatusSet
            | Id::NoteAdd
            | Id::MessageSend => self.timeline().await,
        }
    }

    fn name(&self) -> &'static str {
        self.call.action.name
    }

    async fn cancel_operation(self) -> Outcome {
        let op = self.call.text("opId").to_owned();
        match self
            .space
            .cancel_operation(self.cx.clone(), op.clone())
            .await
        {
            Ok(result) => done(&op, format!("Cancelled the {} operation.", result.kind)),
            Err(error) => fail(self.name(), &op, error),
        }
    }

    async fn comment_reply(self) -> Outcome {
        let id = self.call.text("id").to_owned();
        let resolve = self.call.flag("resolve");
        let text = self.call.raw("text").to_owned();
        let reply = self
            .space
            .reply_comment(self.cx.clone(), id.clone(), text, resolve);
        match reply.await {
            Ok(result) => {
                let message = if result.resolved {
                    "Reply stored; comment resolved."
                } else if result.open && resolve {
                    "Not resolved: the user changed it. It comes back with the next review."
                } else if result.open {
                    "Stays open for the user."
                } else {
                    "Reply stored."
                };
                done(&id, message)
            }
            Err(error) => fail(self.name(), &id, error),
        }
    }

    /// Kira starts the session, so host and Docker stay its own.
    async fn spawn_agent(self) -> Outcome {
        let name = self.call.text("name").to_owned();
        let prompt = self.call.raw("prompt").to_owned();
        if prompt.trim().is_empty() || prompt.len() > MAX_MESSAGE_BYTES {
            return bad(
                self.name(),
                format!("prompt needs 1 to {MAX_MESSAGE_BYTES} bytes."),
            );
        }
        if !launch_message_fits(&prompt) {
            return bad(
                self.name(),
                format!(
                    "prompt is too long once quoted for the command line (limit {MAX_LAUNCH_QUOTED_BYTES} bytes; each ' and \\ counts 4)."
                ),
            );
        }
        let args = LaunchAgentArgs {
            name: name.clone(),
            prompt,
            repo: self.call.text("repo").to_owned(),
            worktree: self.call.text("worktree").to_owned(),
            provider: self.call.text("provider").to_owned(),
            model: self.call.text("model").to_owned(),
            effort: self.call.text("effort").to_owned(),
        };
        let result = match self.space.launch_agent(self.cx.clone(), args).await {
            Ok(result) => result,
            Err(error) => return fail(self.name(), &name, error),
        };
        let with = format!("{} {} {}", result.provider, result.model, result.effort);
        let mut message = format!(
            "Started {} ({}) in {}.",
            result.name,
            with.trim(),
            result.worktree
        );
        if !result.note.is_empty() {
            message.push(' ');
            message.push_str(&result.note);
        }
        let next = format!(
            "Reach it with message.send {{to: \"{}\", text}}.",
            result.name
        );
        one(Item::new(result.name, Status::Done, message), &next)
    }

    /// Another agent's state and last message; it changes nothing.
    async fn read_agent(self) -> Outcome {
        let name = self.call.text("name").to_owned();
        let limit = match self.call.int("limit") {
            None => Some(DEFAULT_READ_BYTES),
            Some(limit) => usize::try_from(limit)
                .ok()
                .filter(|limit| (1..=MAX_REPLY_BYTES).contains(limit)),
        };
        let Some(limit) = limit.filter(|_| !name.is_empty()) else {
            return bad(
                self.name(),
                format!("name is an agent; limit is 1 to {MAX_REPLY_BYTES} bytes."),
            );
        };
        match self
            .space
            .read_agent(self.cx.clone(), name.clone(), limit)
            .await
        {
            Ok(text) => done(&name, text),
            Err(error) => fail(self.name(), &name, error),
        }
    }

    /// Each repo row gets its worktree and prepare script; the user is asked where someone
    /// else's code would run.
    async fn prepare_worktrees(self) -> Outcome {
        let repo = self.call.text("repo").to_owned();
        match self
            .space
            .prepare_worktrees(self.cx.clone(), repo.clone())
            .await
        {
            Ok(result) => Outcome {
                reply: Reply::new(result.items, result.next),
                extra: Vec::new(),
            },
            Err(error) => {
                let id = if repo.is_empty() { "worktrees" } else { &repo };
                fail(self.name(), id, error)
            }
        }
    }

    async fn timeline(self) -> Outcome {
        let reason = self.call.raw("reason").trim().to_owned();
        if let Err(message) = too_long("reason", &reason, MAX_REASON_CHARS) {
            return bad(self.name(), message);
        }
        match self.call.action.id {
            Id::StepsSet => self.set_steps().await,
            Id::StepEnter => self.enter_step().await,
            Id::StepGoto => self.goto_step(reason).await,
            Id::StepDecide => self.decide_step(reason).await,
            Id::WorkflowPick => self.pick_workflow(reason).await,
            Id::StatusSet => self.set_status(reason).await,
            Id::NoteAdd => self.add_note().await,
            _ => self.send_message().await,
        }
    }

    async fn set_steps(self) -> Outcome {
        // A step agent's list is its own step's substeps, one level.
        let (depth, noun) = if self.grant.role == ROLE_ORCHESTRATOR {
            (0, "steps")
        } else {
            (1, "substeps")
        };
        let list = match steps::entries(self.call.value("steps"), depth, "steps") {
            Ok(list) => list,
            Err(message) => return bad(self.name(), message),
        };
        let count = list.len();
        match self.space.set_steps(self.cx.clone(), list).await {
            Ok(block) => done("steps", format!("{count} {noun}.\n{block}")),
            Err(error) => fail(self.name(), "steps", error),
        }
    }

    async fn enter_step(self) -> Outcome {
        let name = self.call.text("name").to_owned();
        if let Err(message) = name_of("name", &name) {
            return bad(self.name(), message);
        }
        match self.space.enter_step(self.cx.clone(), name.clone()).await {
            Ok(block) => done(&name, format!("Entered.\n{block}")),
            Err(error) => fail(self.name(), &name, error),
        }
    }

    async fn goto_step(self, reason: String) -> Outcome {
        let to = self.call.text("to").to_owned();
        if let Err(message) = name_of("to", &to) {
            return bad(self.name(), message);
        }
        match self
            .space
            .goto_step(self.cx.clone(), to.clone(), reason)
            .await
        {
            Ok(block) => done(&to, format!("Moved.\n{block}")),
            Err(error) => fail(self.name(), &to, error),
        }
    }

    async fn decide_step(self, reason: String) -> Outcome {
        let name = self.call.text("name").to_owned();
        let decision = self.call.text("decision").to_owned();
        if let Err(message) = name_of("name", &name) {
            return bad(self.name(), message);
        }
        if !DECISIONS.contains(&decision.as_str()) {
            return bad(
                self.name(),
                format!("decision is one of {}.", DECISIONS.join(", ")),
            );
        }
        let decided = self
            .space
            .decide_step(self.cx.clone(), name.clone(), decision, reason);
        match decided.await {
            Ok(block) => done(&name, format!("Decided.\n{block}")),
            Err(error) => fail(self.name(), &name, error),
        }
    }

    async fn pick_workflow(self, reason: String) -> Outcome {
        let workflow = self.call.text("workflow").to_owned();
        if workflow.is_empty() {
            return bad(self.name(), "workflow needs text.");
        }
        if let Err(message) = too_long("workflow", &workflow, MAX_WORKFLOW_CHARS) {
            return bad(self.name(), message);
        }
        let picked = self
            .space
            .pick_workflow(self.cx.clone(), workflow.clone(), reason);
        match picked.await {
            Ok(()) => done(&workflow, "Recorded."),
            Err(error) => fail(self.name(), &workflow, error),
        }
    }

    async fn set_status(self, reason: String) -> Outcome {
        let text = self.call.text("text").to_owned();
        let set = self.space.set_status(self.cx.clone(), text.clone(), reason);
        match set.await {
            Ok(()) if text.is_empty() => done("status", "Status cleared."),
            Ok(()) => done("status", format!("Status: {text}.")),
            Err(error) => fail(self.name(), "status", error),
        }
    }

    async fn add_note(self) -> Outcome {
        let text = self.call.raw("text").to_owned();
        if text.trim().is_empty() || text.len() > MAX_NOTE_BYTES {
            return bad(
                self.name(),
                format!("text needs 1 to {MAX_NOTE_BYTES} bytes."),
            );
        }
        match self.space.record_note(self.cx.clone(), text).await {
            Ok(()) => done("note", "Saved."),
            Err(error) => fail(self.name(), "note", error),
        }
    }

    async fn send_message(self) -> Outcome {
        let to = self.call.text("to").to_owned();
        let text = self.call.raw("text").to_owned();
        if to.is_empty() || text.trim().is_empty() || text.len() > MAX_MESSAGE_BYTES {
            return bad(
                self.name(),
                format!("to is a recipient; text needs 1 to {MAX_MESSAGE_BYTES} bytes."),
            );
        }
        let message = Message {
            to: to.clone(),
            text,
            branch: self.call.text("branch").to_owned(),
        };
        let result = match self.space.send_message(self.cx.clone(), message).await {
            Ok(result) => result,
            Err(error) => return fail(self.name(), &to, error),
        };
        let noted = |message: String| {
            if result.note.is_empty() {
                message
            } else {
                format!("{message} {}", result.note)
            }
        };
        if !result.queued.is_empty() {
            let message = format!(
                "Queued for {}: no session is open; the next session gets it when it starts.",
                result.queued.join(", ")
            );
            return one(Item::new(to, Status::Pending, noted(message)), "");
        }
        if to == "user" {
            return done(&to, "Sent.");
        }
        let sent = "Sent: an idle session gets it now, a busy one at its turn end.";
        done(&to, noted(sent.to_owned()))
    }

    /// A run's finish (the outcome goes to Kira) or a session stage's; either also lands on the
    /// task timeline.
    async fn finish_step(self) -> Outcome {
        let status = self.call.text("status").to_owned();
        let reason = self.call.raw("reason").to_owned();
        let name = self.call.text("name").to_owned();
        let refuse = |message: String| invalid("step", message, example_call("step.finish"));
        if let Err(message) = too_long("name", &name, MAX_NAME_CHARS) {
            return refuse(message);
        }
        let record = |outcome| {
            let args = FinishStepArgs {
                name: name.clone(),
                outcome,
                reason: reason.trim().to_owned(),
            };
            self.space.finish_step(self.cx.clone(), args)
        };
        let outcome = match status.as_str() {
            finish::DONE => Some(StepOutcome::Done),
            finish::FAILED => Some(StepOutcome::Failed),
            finish::SKIPPED => Some(StepOutcome::Skipped),
            _ => None,
        };
        if self.grant.run_id.is_empty() {
            let Some(outcome) = outcome else {
                return refuse(
                    "status is done, failed or skipped. To ask the user something, say it in your reply."
                        .into(),
                );
            };
            return match record(outcome).await {
                Ok(note) => done("step", note),
                Err(error) => fail("step.finish", "step", error),
            };
        }
        if outcome == Some(StepOutcome::Skipped) {
            return match record(StepOutcome::Skipped).await {
                Ok(block) => done(
                    "step",
                    format!(
                        "Skip recorded; the run is still open. Call step.finish again with one of the step statuses to end it.\n{block}"
                    ),
                ),
                Err(error) => fail("step.finish", "step", error),
            };
        }
        let args = FinishArgs {
            status: status.clone(),
            reason: reason.clone(),
        };
        let finished = match finish::check(args) {
            Ok(finished) => finished,
            Err(message) => return refuse(message),
        };
        self.core.finish(&self.grant.run_id, finished);
        let mut ack = HEADLESS_FINISH_STEP_ACK.text(self.core.texts(), &NoVars::default());
        // The finish stands whatever the timeline says.
        match record(outcome.unwrap_or(StepOutcome::Failed)).await {
            Ok(block) if !block.is_empty() => {
                ack.push('\n');
                ack.push_str(&block);
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(scope = "ade", err = %error, "agentmcp: record step finish");
            }
        }
        let mut outcome = done("step", ack);
        outcome.extra = artifact_blocks(self.core, self.grant, self.cx).await;
        outcome
    }
}

/// The artifacts block of a task grant; a failed listing is a one-line note, never a failed
/// finish. The listing also ends when the grant is released.
pub(crate) async fn artifact_blocks(
    core: &Core,
    grant: &Grant,
    cx: ToolContext,
) -> Vec<ContentBlock> {
    let Some(space) = core.space() else {
        return Vec::new();
    };
    if !grant.space || grant.task_id.is_empty() {
        return Vec::new();
    }
    let listed = tokio::time::timeout(ARTIFACTS_TIMEOUT, space.list_artifacts(cx)).await;
    let list = match listed {
        Ok(Ok(list)) => Some(list),
        Ok(Err(error)) => {
            tracing::warn!(scope = "ade", task = grant.task_id, err = %error, "agentmcp: list artifacts");
            None
        }
        Err(_) => {
            tracing::warn!(
                scope = "ade",
                task = grant.task_id,
                "agentmcp: list artifacts timed out"
            );
            None
        }
    };
    vec![ContentBlock::text(artifacts::block(core.texts(), list))]
}
