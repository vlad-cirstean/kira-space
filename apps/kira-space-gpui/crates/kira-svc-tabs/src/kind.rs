//! The kinds of tab, and the envelope of a tab record the schema cannot check.

use kira_base::ids::{MAX_CLIENT_ID_BYTES, is_client_id};
use kira_wire::model::TabRecord;

/// The database module's kinds.
const DB: [&str; 10] = [
    "data",
    "definition",
    "console",
    "document",
    "keyvalue",
    "stream",
    "browse",
    "http-request",
    "grpc-request",
    "environments-editor",
];

/// The repository workbench kinds and the shared workbench ones.
const SPACE: [&str; 7] = [
    "repo-graph",
    "repo-file",
    "local-file",
    "repo-diff",
    "repo-multi-diff",
    "terminal",
    "script-run",
];

/// The workspace of the Runs module's terminals.
const AUTOMATIONS: &str = "automations";

pub(crate) fn renderable(kind: &str) -> bool {
    DB.contains(&kind) || SPACE.contains(&kind)
}

/// A kind that never persists across restarts: a move writes no row for it.
pub fn is_session(kind: &str) -> bool {
    matches!(kind, "terminal" | "script-run")
}

/// Whether a tab may move between windows.
pub(crate) fn movable(tab: &TabRecord) -> bool {
    match tab.kind.as_str() {
        "script-run" => true,
        "terminal" => tab.workspace_id.as_deref() == Some(AUTOMATIONS),
        kind => DB.contains(&kind),
    }
}

/// What `List` enforces on read, and the identity fields. The error is the Go app's text.
pub(crate) fn validate(tab: &TabRecord) -> Result<(), String> {
    let id = &tab.id;
    let why = if id.is_empty() {
        "model: tab: id is required".to_owned()
    } else if !is_client_id(id) {
        format!(
            "model: tab: id must be 1 to {MAX_CLIENT_ID_BYTES} characters of letters, digits, _ : -"
        )
    } else if tab.path.is_empty() {
        format!("model: tab {id:?}: path is required")
    } else if !renderable(&tab.kind) {
        format!("model: tab {id:?}: unrecognised kind {:?}", tab.kind)
    } else if !tab.state.is_object() {
        format!("model: tab {id:?}: state must be a JSON object")
    } else if !DB.contains(&tab.kind.as_str())
        && tab.workspace_id.as_deref().is_none_or(str::is_empty)
    {
        format!("model: tab {id:?}: workspaceId is required")
    } else {
        return Ok(());
    };
    Err(format!("invalid tab: {why}"))
}
