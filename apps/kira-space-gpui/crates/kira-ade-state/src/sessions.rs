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

/// The task's running orchestrator: its newest TUI session tied to no branch.
pub fn running_orchestrator<'a>(sessions: &'a [Session], task_id: &str) -> Option<&'a Session> {
    sessions
        .iter()
        .filter(|s| {
            s.task_id == task_id
                && s.mode == "tui"
                && s.branch_id.is_empty()
                && s.state == "running"
        })
        .max_by_key(|s| s.started_at)
}
