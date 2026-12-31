//! What a session is doing, and the order its states are urgent in.

use kira_wire::adewire::Session;
use kira_wire::approvals::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActivityKind {
    Input,
    Unseen,
    Working,
    Waiting,
    Idle,
    Stopped,
}

impl ActivityKind {
    /// As the `data-kind` of a mark shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Unseen => "unseen",
            Self::Working => "working",
            Self::Waiting => "waiting",
            Self::Idle => "idle",
            Self::Stopped => "stopped",
        }
    }

    /// The catalog key of the state's label.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Input => "space.ade.activity.input.status",
            Self::Unseen => "space.ade.activity.unseen.status",
            Self::Working => "space.ade.activity.working.status",
            Self::Waiting => "space.ade.activity.waiting.status",
            Self::Idle => "common.state.idle.status",
            Self::Stopped => "space.ade.activity.stopped.status",
        }
    }
}

/// A busy running session shows that; else unseen; else idle or stopped.
pub fn activity_kind(session: &Session) -> ActivityKind {
    let running = session.state == "running";
    match session.activity.as_str() {
        "input" if running => ActivityKind::Input,
        "working" if running => ActivityKind::Working,
        "waiting" if running => ActivityKind::Waiting,
        _ if session.unseen => ActivityKind::Unseen,
        _ if !running => ActivityKind::Stopped,
        _ => ActivityKind::Idle,
    }
}

/// Counts of each kind present, most urgent first.
pub fn count_kinds(kinds: impl IntoIterator<Item = ActivityKind>) -> Vec<(ActivityKind, usize)> {
    let mut all: Vec<ActivityKind> = kinds.into_iter().collect();
    all.sort();
    all.chunk_by(|a, b| a == b)
        .map(|run| (run[0], run.len()))
        .collect()
}

/// The phase the agent hook of a terminal reported last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookState {
    /// `attention`, `working`, `waiting` or `idle`.
    pub phase: String,
    pub background: i64,
    /// When the app received it.
    pub at: Option<i64>,
}

/// A running TUI's activity comes from the agent hooks, not the server: no hook reads idle, idle
/// with background tasks reads working, an armed wake reads waiting.
pub fn with_tui_activity(session: &mut Session, hook: Option<&HookState>) {
    if session.mode != "tui" || session.state != "running" {
        return;
    }
    let phase = hook.map_or("idle", |h| match h.phase.as_str() {
        "attention" => "input",
        "working" => "working",
        "waiting" => "waiting",
        _ => "idle",
    });
    let background = hook.map_or(session.background, |h| h.background);
    let activity = if phase == "idle" && background > 0 {
        "working"
    } else {
        phase
    };
    session.activity = activity.to_string();
    if let Some(at) = hook.and_then(|h| h.at) {
        session.last_active_at = session.last_active_at.max(at);
    }
}

/// A tool call held for approval reads `working` to the agent's hooks; its session asks for the
/// user.
pub fn with_held(sessions: &mut [Session], queue: &[Item]) {
    for session in sessions {
        if session.state == "running" && queue.iter().any(|i| i.origin.session == session.id) {
            session.activity = "input".to_string();
        }
    }
}

/// Tasks with a held request that no running session covers: the asking one is not among them, and
/// none of the task's asks already.
pub fn held_uncovered(running: &[Session], queue: &[Item]) -> Vec<String> {
    let mut tasks: Vec<String> = queue
        .iter()
        .filter(|item| !item.origin.task_id.is_empty())
        .filter(|item| !running.iter().any(|s| s.id == item.origin.session))
        .map(|item| item.origin.task_id.clone())
        .filter(|task| {
            !running
                .iter()
                .any(|s| s.task_id == *task && activity_kind(s) == ActivityKind::Input)
        })
        .collect();
    tasks.sort();
    tasks.dedup();
    tasks
}
