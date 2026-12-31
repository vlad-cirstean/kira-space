//! The ADE's session list.

use gpui::App;
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_wire::adewire::{Session, SessionsResult};
use kira_wire::bridge::ADE_TASK_SERVICE_SESSIONS;

/// Every ADE session; the `adetask sessions` push renews it.
pub fn query(cx: &mut App) -> Result<Query<SessionsResult>, serde_json::Error> {
    let key = Key::new(ADE_TASK_SERVICE_SESSIONS, &[])?;
    Ok(Query::new(&key, Keep::Idle, cx))
}

/// What a session is called: a spawned agent has its own name, the orchestrator has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionName<'a> {
    Orchestrator,
    Named(&'a str),
}

impl<'a> SessionName<'a> {
    fn of(session: &'a Session) -> Self {
        if session.name.is_empty() {
            Self::Orchestrator
        } else {
            Self::Named(&session.name)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionTitle<'a> {
    pub name: SessionName<'a>,
    /// From 2, when an earlier running session of the task has the same name.
    pub nth: Option<usize>,
}

/// The session's title among `all` sessions. Only running ones are numbered, by start then id.
pub fn session_title<'a>(session: &'a Session, all: &[Session]) -> SessionTitle<'a> {
    let name = SessionName::of(session);
    let mut nth = 1;
    if session.state == "running" {
        nth += all
            .iter()
            .filter(|s| {
                s.task_id == session.task_id
                    && s.state == "running"
                    && SessionName::of(s) == name
                    && (s.started_at, &s.id) < (session.started_at, &session.id)
            })
            .count();
    }
    SessionTitle {
        name,
        nth: (nth > 1).then_some(nth),
    }
}

/// The task's running orchestrator: its newest TUI session with no name.
pub fn running_orchestrator<'a>(sessions: &'a [Session], task_id: &str) -> Option<&'a Session> {
    sessions
        .iter()
        .filter(|s| {
            s.task_id == task_id && s.mode == "tui" && s.name.is_empty() && s.state == "running"
        })
        .max_by_key(|s| s.started_at)
}
