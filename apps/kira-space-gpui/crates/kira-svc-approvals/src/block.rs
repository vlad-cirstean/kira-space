//! What the Go data program asks of the queue, and how its approvals are answered. Only its own
//! kinds come through a door, so a faulty program cannot raise or answer a git, quit or task
//! prompt.

use std::sync::Weak;

use kira_base::text::cut_to;
use kira_service::{BoxFuture, Ctx, ServiceError, codes};
use kira_svc_prompts::Opened;
use kira_wire::Json;
use kira_wire::approvals::{Item, Operation, Origin, Target};
use kira_wire::door;
use kira_wire::door_in::DOOR_APPROVALS_ANSWER;
use kira_wire::prompts::Kind;

use crate::service::{ApprovalsService, Owner};

/// The approval kinds the data program raises and answers.
pub const BLOCK_KINDS: [&str; 6] = [
    "db.query",
    "db.response",
    "db.exemption",
    "script.run",
    "exec.run",
    "exec.response",
];

/// The prompts it opens.
const BLOCK_PROMPTS: [Kind; 2] = [Kind::MCP_HELD, Kind::MASKING];

pub(crate) struct BlockOwner {
    service: Weak<ApprovalsService>,
}

impl BlockOwner {
    pub(crate) fn new(service: Weak<ApprovalsService>) -> Self {
        Self { service }
    }
}

impl Owner for BlockOwner {
    fn answer(
        &self,
        reference: String,
        approve: bool,
        options: Json,
    ) -> BoxFuture<'static, Result<(), ServiceError>> {
        // Detached: a window that stops waiting does not withdraw the answer.
        let ctx = self
            .service
            .upgrade()
            .and_then(|service| service.ctx.get().map(Ctx::detached));
        Box::pin(async move {
            let Some(ctx) = ctx else {
                return Err(ServiceError::new(
                    codes::UNAVAILABLE,
                    "approvals have not started",
                ));
            };
            let answer = door::ApprovalAnswer {
                r#ref: reference,
                approve,
                options,
            };
            match ctx.door(DOOR_APPROVALS_ANSWER, answer).await {
                Ok(_) => Ok(()),
                Err(error) => {
                    tracing::debug!(
                        scope = "approvals",
                        code = error.code,
                        "answer a block approval"
                    );
                    Err(error)
                }
            }
        })
    }
}

fn dropped(kind: &str) {
    tracing::warn!(
        scope = "approvals",
        kind = %cut_to(kind, 64, "…"),
        "a request of a kind the data program does not own is dropped"
    );
}

/// Whether `id` is `<kind>:<reference>` of the program's kind `kind`.
fn owns(kind: &str, id: &str) -> bool {
    BLOCK_KINDS.contains(&kind)
        && id
            .strip_prefix(kind)
            .and_then(|rest| rest.strip_prefix(':'))
            .is_some_and(|reference| !reference.is_empty())
}

fn block_prompt(kind: &str) -> Option<Kind> {
    let found = BLOCK_PROMPTS.into_iter().find(|owned| owned.0 == kind);
    if found.is_none() {
        dropped(kind);
    }
    found
}

impl ApprovalsService {
    pub(crate) fn door_put(&self, approval: door::Approval) {
        if !owns(&approval.kind, &approval.id) {
            return dropped(&approval.kind);
        }
        let (origin, target, operation) = (approval.origin, approval.target, approval.operation);
        let item = Item {
            id: approval.id,
            kind: approval.kind,
            created_at: approval.created_at,
            expires_at: approval.expires_at,
            origin: Origin {
                client: origin.client,
                cwd: origin.cwd,
                task: origin.task,
                task_id: origin.task_id,
                step: origin.step,
                source: origin.source,
                session: origin.session,
            },
            target: Target {
                name: target.name,
                kind: target.kind,
                color: target.color,
                read_only: target.read_only,
                location: target.location,
            },
            operation: Operation {
                class: operation.class,
                tone: operation.tone,
            },
            reason: approval.reason,
            agent_note: approval.agent_note,
            payload: approval.payload,
        };
        self.put(item, approval.title);
    }

    pub(crate) fn door_remove(&self, approval: &door::ApprovalRef) {
        let kind = approval.id.split_once(':').map_or("", |(kind, _)| kind);
        if !owns(kind, &approval.id) {
            return dropped(kind);
        }
        self.remove(&approval.id);
    }

    pub(crate) fn door_open(&self, prompt: door::PromptOpen) {
        let Some(kind) = block_prompt(&prompt.kind) else {
            return;
        };
        let mut state = self.state();
        state
            .block_prompts
            .insert((kind.0.clone(), prompt.r#ref.clone()));
        self.router.open(Opened {
            kind,
            reference: prompt.r#ref,
            origin: String::new(),
            title: prompt.title,
            created_at: (prompt.created_at != 0).then_some(prompt.created_at),
        });
    }

    pub(crate) fn door_close(&self, prompt: door::PromptRef) {
        let Some(kind) = block_prompt(&prompt.kind) else {
            return;
        };
        let mut state = self.state();
        state
            .block_prompts
            .remove(&(kind.0.clone(), prompt.r#ref.clone()));
        self.router.close(&kind, &prompt.r#ref);
    }
}

#[cfg(test)]
mod tests {
    use super::BLOCK_KINDS;

    /// The program's own constants, which the door generator does not write out.
    const GO: &str = include_str!("../../../../kira-space/internal/door/shared.go");

    #[test]
    fn the_kinds_are_the_programs() {
        let theirs: Vec<&str> = GO
            .lines()
            .filter(|line| line.trim_start().starts_with("Approval"))
            .filter_map(|line| line.split('"').nth(1))
            .collect();
        assert_eq!(theirs, BLOCK_KINDS);
    }
}
