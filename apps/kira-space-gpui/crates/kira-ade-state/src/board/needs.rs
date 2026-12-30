//! What an agent raised on a task: a tool call held for approval, a question, a review request.
//! Kira derives no wait of its own. The phone holds the same rules in TypeScript: `tests/twins`
//! keeps them equal.

use std::collections::{HashMap, HashSet};

use kira_wire::adewire::{Board, Session};

/// Most urgent first; ties break oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WaitKind {
    Approval,
    Question,
    ReviewRequested,
}

impl WaitKind {
    /// The web's name of the kind.
    pub fn name(self) -> &'static str {
        match self {
            Self::Approval => "approval",
            Self::Question => "question",
            Self::ReviewRequested => "review requested",
        }
    }

    /// The catalog key of the kind's label.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Approval => "space.ade.needs.kind.approval.label",
            Self::Question => "common.kind.question.label",
            Self::ReviewRequested => "space.ade.needs.kind.reviewRequested.label",
        }
    }
}

/// The values a wait's sentence names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Approval,
    ReviewRequested,
    /// A `branch` of `None` is the task folder, an empty one a branch not created yet.
    Question {
        branch: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsItem {
    pub id: String,
    pub kind: WaitKind,
    pub task_id: String,
    /// The asking session of a question; empty otherwise.
    pub session_id: String,
    pub what: What,
    pub age_ms: Option<i64>,
}

pub struct NeedsInput<'a> {
    pub board: &'a Board,
    pub sessions: &'a [Session],
    /// Tasks with a pending agent approval.
    pub approval_tasks: &'a HashSet<String>,
    pub now_ms: i64,
}

fn item(kind: WaitKind, id: String, task_id: &str, what: What) -> NeedsItem {
    NeedsItem {
        id,
        kind,
        task_id: task_id.to_string(),
        session_id: String::new(),
        what,
        age_ms: None,
    }
}

pub fn needs_you(input: &NeedsInput) -> Vec<NeedsItem> {
    let mut out = Vec::new();
    for task in &input.board.tasks {
        let id = &task.id;
        if input.approval_tasks.contains(id) {
            out.push(item(
                WaitKind::Approval,
                format!("approval:{id}"),
                id,
                What::Approval,
            ));
        }
        if task.needs_you {
            out.push(item(
                WaitKind::ReviewRequested,
                format!("review:{id}"),
                id,
                What::ReviewRequested,
            ));
        }
    }
    let branches: HashMap<&str, &str> = input
        .board
        .branches
        .iter()
        .map(|b| (b.id.as_str(), b.name.as_str()))
        .collect();
    let tasks: HashSet<&str> = input.board.tasks.iter().map(|t| t.id.as_str()).collect();
    for session in input.sessions {
        let asks =
            session.mode == "tui" && session.state == "running" && session.activity == "input";
        if !asks || !tasks.contains(session.task_id.as_str()) {
            continue;
        }
        let branch = (!session.branch_id.is_empty()).then(|| {
            branches
                .get(session.branch_id.as_str())
                .map_or_else(String::new, |name| (*name).to_string())
        });
        let asked = item(
            WaitKind::Question,
            format!("question:{}", session.id),
            &session.task_id,
            What::Question { branch },
        );
        out.push(NeedsItem {
            session_id: session.id.clone(),
            age_ms: (session.last_active_at != 0)
                .then(|| (input.now_ms - session.last_active_at).max(0)),
            ..asked
        });
    }
    out.sort_by_key(|i| (i.kind, std::cmp::Reverse(i.age_ms.unwrap_or(-1))));
    out
}
