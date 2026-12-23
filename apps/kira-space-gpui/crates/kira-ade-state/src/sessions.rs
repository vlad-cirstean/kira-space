//! The ADE's session list.

use gpui::App;
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_wire::adewire::SessionsResult;
use kira_wire::bridge::ADE_TASK_SERVICE_SESSIONS;

/// Every ADE session; the `adetask sessions` push renews it.
pub fn query(cx: &mut App) -> Result<Query<SessionsResult>, serde_json::Error> {
    let key = Key::new(ADE_TASK_SERVICE_SESSIONS, &[])?;
    Ok(Query::new(&key, Keep::Idle, cx))
}
