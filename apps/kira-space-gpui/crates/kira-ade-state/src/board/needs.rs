//! What a task waits on, derived from facts Kira already holds; no wait is stored. The phone holds
//! the same rules in TypeScript: `tests/twins` keeps them equal.

use std::collections::{HashMap, HashSet};

use kira_wire::adewire::{Board, Branch, ChangeRequest, Session, Task};

use crate::activity::{ActivityKind, activity_kind};

/// Most urgent first; ties break oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WaitKind {
    RequestQueued,
    SetupFailed,
    Approval,
    Question,
    SandboxBlocked,
    ReviewRequested,
    CiFailed,
    RebasePending,
    Uncommitted,
    PushPending,
    IdleLong,
    Finished,
    WorktreeUnattached,
    CiRunning,
    PrAwaitingMerge,
    StaleMerge,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitTone {
    Error,
    Warn,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsAction {
    Open,
    Approve,
    SeeError,
    ReMerge,
    Acknowledge,
    Attach,
}

impl WaitKind {
    /// The web's name of the kind.
    pub fn name(self) -> &'static str {
        match self {
            Self::RequestQueued => "request queued",
            Self::SetupFailed => "setup failed",
            Self::Approval => "approval",
            Self::Question => "question",
            Self::SandboxBlocked => "sandbox blocked",
            Self::ReviewRequested => "review requested",
            Self::CiFailed => "CI failed",
            Self::RebasePending => "rebase pending",
            Self::Uncommitted => "uncommitted",
            Self::PushPending => "push pending",
            Self::IdleLong => "idle long",
            Self::Finished => "finished",
            Self::WorktreeUnattached => "worktree unattached",
            Self::CiRunning => "CI running",
            Self::PrAwaitingMerge => "PR awaiting merge",
            Self::StaleMerge => "stale merge",
            Self::Stopped => "stopped",
        }
    }

    /// The catalog key of the kind's label.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::RequestQueued => "space.ade.needs.kind.requestQueued.label",
            Self::SetupFailed => "space.ade.needs.kind.setupFailed.label",
            Self::Approval => "space.ade.needs.kind.approval.label",
            Self::SandboxBlocked => "space.ade.needs.kind.sandboxBlocked.label",
            Self::ReviewRequested => "space.ade.needs.kind.reviewRequested.label",
            Self::CiFailed => "space.ade.needs.kind.ciFailed.label",
            Self::RebasePending => "space.ade.needs.kind.rebasePending.label",
            Self::Uncommitted => "space.ade.needs.kind.uncommitted.label",
            Self::PushPending => "space.ade.needs.kind.pushPending.label",
            Self::IdleLong => "space.ade.needs.kind.idleLong.label",
            Self::Finished => "space.ade.needs.kind.finished.label",
            Self::WorktreeUnattached => "space.ade.needs.kind.worktreeUnattached.label",
            Self::CiRunning => "space.ade.needs.kind.ciRunning.label",
            Self::PrAwaitingMerge => "space.ade.needs.kind.prAwaitingMerge.label",
            Self::StaleMerge => "space.ade.needs.kind.staleMerge.label",
            Self::Stopped => "space.ade.needs.kind.stopped.label",
            Self::Question => "common.kind.question.label",
        }
    }

    pub fn tone(self) -> WaitTone {
        match self {
            Self::SetupFailed | Self::CiFailed => WaitTone::Error,
            Self::Finished
            | Self::WorktreeUnattached
            | Self::CiRunning
            | Self::PrAwaitingMerge
            | Self::Stopped => WaitTone::Info,
            _ => WaitTone::Warn,
        }
    }

    pub fn action(self) -> NeedsAction {
        match self {
            Self::SetupFailed => NeedsAction::SeeError,
            Self::Approval => NeedsAction::Approve,
            Self::SandboxBlocked => NeedsAction::Acknowledge,
            Self::WorktreeUnattached => NeedsAction::Attach,
            Self::StaleMerge => NeedsAction::ReMerge,
            _ => NeedsAction::Open,
        }
    }
}

impl NeedsAction {
    /// The web's name of the action.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Approve => "Approve",
            Self::SeeError => "See error",
            Self::ReMerge => "Re-merge",
            Self::Acknowledge => "Acknowledge",
            Self::Attach => "Attach",
        }
    }
}

/// A busy session with no hook event for this long: one tool call normally ends well within it.
const IDLE_LONG_MS: i64 = 30 * 60_000;

/// The values a wait's sentence names. A `branch` of `None` is the task folder, an empty one a
/// branch not created yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Unattached {
        path: String,
        branch: String,
    },
    RequestQueued {
        count: i64,
    },
    Approval,
    SandboxDenied {
        op: String,
        target: String,
    },
    ReviewRequested,
    StopSync,
    StopStep {
        step: String,
    },
    Question {
        branch: Option<String>,
    },
    Finished {
        branch: Option<String>,
    },
    IdleLong {
        branch: Option<String>,
        idle_ms: i64,
    },
    RebasePending {
        branch: Option<String>,
    },
    Uncommitted {
        branch: Option<String>,
        count: usize,
    },
    PushPending {
        branch: Option<String>,
    },
    CiFailed {
        branch: Option<String>,
        number: i64,
    },
    CiRunning {
        branch: Option<String>,
        number: i64,
    },
    PrAwaitingMerge {
        branch: Option<String>,
        number: i64,
    },
    SetupFailed {
        branch: Option<String>,
    },
    StaleMerge {
        branch: Option<String>,
        target: String,
    },
}

/// An extra fact of a wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Tool(String),
    Note(String),
    SetupTook(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsItem {
    pub id: String,
    pub kind: WaitKind,
    pub task_id: String,
    /// Empty for a task-level item.
    pub branch_id: String,
    pub session_id: String,
    pub what: What,
    pub detail: Option<Detail>,
    pub age_ms: Option<i64>,
    /// The worktree an `Attach` item gives to the task, as repo and path.
    pub worktree: Option<(String, String)>,
}

/// Distinct wait kinds, most urgent first, capped at `max`, and the count left out. `waits` come
/// most urgent first.
pub fn status_kinds(waits: &[NeedsItem], max: usize) -> (Vec<WaitKind>, usize) {
    let mut kinds: Vec<WaitKind> = waits.iter().map(|w| w.kind).collect();
    kinds.dedup();
    let more = kinds.len().saturating_sub(max);
    kinds.truncate(max);
    (kinds, more)
}

pub struct NeedsInput<'a> {
    pub board: &'a Board,
    pub sessions: &'a [Session],
    /// By branch id.
    pub change_requests: &'a HashMap<String, ChangeRequest>,
    /// Tasks with a pending agent approval.
    pub approval_tasks: &'a HashSet<String>,
    pub now_ms: i64,
}

struct Context<'a> {
    input: &'a NeedsInput<'a>,
    branches: HashMap<&'a str, &'a Branch>,
    /// Sessions by branch id.
    sessions_of: HashMap<&'a str, Vec<&'a Session>>,
}

impl Context<'_> {
    fn name_of(&self, branch_id: &str) -> Option<String> {
        (!branch_id.is_empty()).then(|| {
            self.branches
                .get(branch_id)
                .map_or_else(String::new, |b| b.name.clone())
        })
    }

    fn age(&self, at: i64) -> Option<i64> {
        (at != 0).then(|| (self.input.now_ms - at).max(0))
    }
}

fn item(kind: WaitKind, id: String, task_id: &str, what: What) -> NeedsItem {
    NeedsItem {
        id,
        kind,
        task_id: task_id.to_string(),
        branch_id: String::new(),
        session_id: String::new(),
        what,
        detail: None,
        age_ms: None,
        worktree: None,
    }
}

fn task_items(context: &Context, task: &Task, out: &mut Vec<NeedsItem>) {
    let id = &task.id;
    for w in &context.input.board.unattached {
        if !w.candidates.contains(id) {
            continue;
        }
        let what = What::Unattached {
            path: w.path.clone(),
            branch: w.branch.clone(),
        };
        out.push(NeedsItem {
            age_ms: context.age(w.seen_at),
            worktree: Some((w.code_repo_id.clone(), w.path.clone())),
            ..item(
                WaitKind::WorktreeUnattached,
                format!("unattached:{id}:{}", w.path),
                id,
                what,
            )
        });
    }
    if task.orchestrator.state == "off" && task.orchestrator.waiting > 0 {
        let count = task.orchestrator.waiting;
        out.push(item(
            WaitKind::RequestQueued,
            format!("requests:{id}"),
            id,
            What::RequestQueued { count },
        ));
    }
    if context.input.approval_tasks.contains(id) {
        out.push(item(
            WaitKind::Approval,
            format!("approval:{id}"),
            id,
            What::Approval,
        ));
    }
    if let Some(denial) = &task.sandbox_denial {
        let what = What::SandboxDenied {
            op: denial.op.clone(),
            target: denial.target.clone(),
        };
        out.push(NeedsItem {
            session_id: denial.session_id.clone(),
            age_ms: context.age(denial.at),
            ..item(WaitKind::SandboxBlocked, format!("sandbox:{id}"), id, what)
        });
    }
    if task.needs_you {
        out.push(item(
            WaitKind::ReviewRequested,
            format!("review:{id}"),
            id,
            What::ReviewRequested,
        ));
    }
    if let Some(reminder) = &task.reminder {
        let what = if reminder.kind == "sync" {
            What::StopSync
        } else {
            What::StopStep {
                step: reminder.step.clone(),
            }
        };
        out.push(NeedsItem {
            age_ms: context.age(reminder.at),
            ..item(WaitKind::Stopped, format!("stopped:{id}"), id, what)
        });
    }
}

fn session_items(context: &Context, out: &mut Vec<NeedsItem>) {
    let tasks: HashSet<&str> = context
        .input
        .board
        .tasks
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    for session in context.input.sessions {
        if !tasks.contains(session.task_id.as_str()) {
            continue;
        }
        let of_session = |kind, id: String, what, at| NeedsItem {
            branch_id: session.branch_id.clone(),
            session_id: session.id.clone(),
            age_ms: context.age(at),
            ..item(kind, id, &session.task_id, what)
        };
        let id = &session.id;
        let kind = activity_kind(session);
        let running = session.mode == "tui" && session.state == "running";
        let branch = context.name_of(&session.branch_id);
        if running && session.activity == "input" {
            out.push(of_session(
                WaitKind::Question,
                format!("question:{id}"),
                What::Question {
                    branch: branch.clone(),
                },
                session.last_active_at,
            ));
        }
        if kind == ActivityKind::Unseen {
            out.push(of_session(
                WaitKind::Finished,
                format!("finished:{id}"),
                What::Finished {
                    branch: branch.clone(),
                },
                session.last_active_at,
            ));
        }
        let seen = session.last_active_at.max(session.last_tool_at);
        let idle_ms = context.input.now_ms - seen;
        let busy = matches!(kind, ActivityKind::Working | ActivityKind::Waiting);
        if running && busy && idle_ms >= IDLE_LONG_MS {
            let tool =
                (!session.last_tool.is_empty()).then(|| Detail::Tool(session.last_tool.clone()));
            out.push(NeedsItem {
                detail: tool,
                ..of_session(
                    WaitKind::IdleLong,
                    format!("idle:{id}"),
                    What::IdleLong { branch, idle_ms },
                    seen,
                )
            });
        }
    }
}

fn of_branch(kind: WaitKind, prefix: &str, branch: &Branch, what: What) -> NeedsItem {
    NeedsItem {
        branch_id: branch.id.clone(),
        ..item(
            kind,
            format!("{prefix}:{}", branch.id),
            &branch.task_id,
            what,
        )
    }
}

/// Dirty files on a branch whose sessions all ended; hand work that never had a session is not
/// "after the session ended".
fn uncommitted_item(context: &Context, branch: &Branch) -> Option<NeedsItem> {
    let sessions = context.sessions_of.get(branch.id.as_str())?;
    if branch.dirty.is_empty() || sessions.iter().any(|s| s.state == "running") {
        return None;
    }
    let last = sessions.iter().max_by_key(|s| s.last_active_at)?;
    let what = What::Uncommitted {
        branch: context.name_of(&branch.id),
        count: branch.dirty.len(),
    };
    Some(NeedsItem {
        session_id: last.id.clone(),
        age_ms: context.age(last.last_active_at),
        ..of_branch(WaitKind::Uncommitted, "uncommitted", branch, what)
    })
}

fn push_item(context: &Context, branch: &Branch) -> Option<NeedsItem> {
    if branch.merged_into_main || branch.name.is_empty() {
        return None;
    }
    let pushed = !branch.remote_tip.is_empty() && branch.remote_tip == branch.tip;
    let unpushed = branch.upstream.is_empty() && !pushed && branch.ahead > 0;
    (branch.upstream_ahead > 0 || unpushed).then(|| {
        let what = What::PushPending {
            branch: context.name_of(&branch.id),
        };
        of_branch(WaitKind::PushPending, "push", branch, what)
    })
}

/// CI and merge waits of the branch's open pull request.
fn pr_item(context: &Context, branch: &Branch) -> Option<NeedsItem> {
    let request = context.input.change_requests.get(&branch.id)?;
    if request.state != "open" && request.state != "draft" {
        return None;
    }
    let name = context.name_of(&branch.id);
    let number = request.number;
    let wait = |kind, prefix, what| Some(of_branch(kind, prefix, branch, what));
    match request.checks_state.to_lowercase().as_str() {
        "failure" | "error" => wait(
            WaitKind::CiFailed,
            "ci",
            What::CiFailed {
                branch: name,
                number,
            },
        ),
        "pending" | "expected" => wait(
            WaitKind::CiRunning,
            "ci",
            What::CiRunning {
                branch: name,
                number,
            },
        ),
        _ if request.state == "open" => wait(
            WaitKind::PrAwaitingMerge,
            "pr",
            What::PrAwaitingMerge {
                branch: name,
                number,
            },
        ),
        _ => None,
    }
}

fn branch_items(context: &Context, out: &mut Vec<NeedsItem>) {
    for branch in &context.input.board.branches {
        if branch.kind == "mine" {
            if !branch.base_pending_from.is_empty() {
                let what = What::RebasePending {
                    branch: context.name_of(&branch.id),
                };
                out.push(of_branch(WaitKind::RebasePending, "rebase", branch, what));
            }
            out.extend(uncommitted_item(context, branch));
            out.extend(push_item(context, branch));
            out.extend(pr_item(context, branch));
        }
        if let Some(setup) = branch.setup.as_ref().filter(|s| s.state == "failed") {
            let what = What::SetupFailed {
                branch: context.name_of(&branch.id),
            };
            let detail = if !setup.note.is_empty() {
                Some(Detail::Note(setup.note.clone()))
            } else {
                setup
                    .finished_at
                    .map(|end| Detail::SetupTook(end - setup.started_at))
            };
            out.push(NeedsItem {
                detail,
                age_ms: setup.finished_at.and_then(|at| context.age(at)),
                ..of_branch(WaitKind::SetupFailed, "setup", branch, what)
            });
        }
        for stale in branch.integration.iter().filter(|i| i.status == "stale") {
            let what = What::StaleMerge {
                branch: context.name_of(&branch.id),
                target: stale.target.clone(),
            };
            out.push(NeedsItem {
                id: format!("stale:{}:{}", branch.id, stale.target),
                ..of_branch(WaitKind::StaleMerge, "stale", branch, what)
            });
        }
    }
}

pub fn needs_you(input: &NeedsInput) -> Vec<NeedsItem> {
    let branches = input
        .board
        .branches
        .iter()
        .map(|b| (b.id.as_str(), b))
        .collect();
    let mut sessions_of: HashMap<&str, Vec<&Session>> = HashMap::new();
    for session in input.sessions.iter().filter(|s| !s.branch_id.is_empty()) {
        sessions_of
            .entry(&session.branch_id)
            .or_default()
            .push(session);
    }
    let context = Context {
        input,
        branches,
        sessions_of,
    };
    let mut out = Vec::new();
    for task in &input.board.tasks {
        task_items(&context, task, &mut out);
    }
    session_items(&context, &mut out);
    branch_items(&context, &mut out);
    out.sort_by_key(|i| (i.kind, std::cmp::Reverse(i.age_ms.unwrap_or(-1))));
    out
}
