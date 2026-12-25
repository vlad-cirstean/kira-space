//! What a restart cut, as the rows the dialog offers.

use std::collections::HashMap;

use gpui::App;
use kira_core::restore::{Choice, Row, RowState, docker_rows, script_row};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_wire::ade::AgentItem;
use kira_wire::sessionrestore::State;

/// Something in the offer the person can start now.
pub(super) fn has_ready(state: &State) -> bool {
    state.scripts.iter().any(|item| item.status == "ready")
        || (state.docker.state == "pending"
            && state.docker.items.iter().any(|i| i.status == "restorable"))
        || state.agents.iter().any(|agent| agent.state == "ready")
}

/// Every row of `state`; `errors` holds the last restore failure by row or container id.
pub(super) fn rows(state: &State, errors: &HashMap<String, String>, cx: &App) -> Vec<Row> {
    let scripts = t(cx, common::MODULE_SCRIPTS_LABEL, &[]).to_string();
    let agents = t(cx, common::MODULE_AGENTS_LABEL, &[]).to_string();
    let mut out: Vec<Row> = state
        .scripts
        .iter()
        .map(|item| script_row(item, &scripts, errors, cx))
        .collect();
    if state.docker.state == "pending" {
        let group = t(cx, common::PRODUCT_DOCKER_LABEL, &[]).to_string();
        out.extend(docker_rows(&state.docker, errors, &group, cx));
    }
    out.extend(
        state
            .agents
            .iter()
            .map(|item| agent_row(item, &agents, errors, cx)),
    );
    out
}

fn agent_row(item: &AgentItem, group: &str, errors: &HashMap<String, String>, cx: &App) -> Row {
    let mut row = Row::new(&item.id, item.task_title.clone(), &item.state, group);
    row.badges.push(item.provider.clone());
    if !item.branch_label.is_empty() {
        row.badges.push(item.branch_label.clone());
    }
    if item.working {
        row.badges
            .push(t(cx, space::RESTORE_WORKING_LABEL, &[]).to_string());
    }
    if item.state != "ready" {
        row.state = RowState::Unavailable;
        row.reason = item.reason.clone();
    }
    row.error = errors.get(&item.id).cloned().unwrap_or_default();
    row.toggle_label = Some(t(cx, common::ACTION_RESUME_LABEL, &[]).to_string());
    row.choice = Some(Choice {
        label: t(cx, common::CONTINUE_LABEL, &[]).to_string(),
        required: item.r#continue == "required",
        default: item.continue_default,
    });
    row
}
