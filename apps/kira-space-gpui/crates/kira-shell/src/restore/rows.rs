//! What a restart cut, as the rows the dialog offers.

use std::collections::HashMap;

use gpui::App;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{automations, common, docker, space};
use kira_wire::ade::AgentItem;
use kira_wire::docker::RestoreState;
use kira_wire::scriptruns::{RestoreItem, Trigger};
use kira_wire::sessionrestore::State;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RowState {
    /// Selectable.
    Ready,
    /// Starts on its own.
    Waiting,
    Unavailable,
}

/// A second choice on a row, on only while the row is chosen.
#[derive(Clone)]
pub(super) struct Choice {
    pub label: String,
    /// Always on.
    pub required: bool,
    pub default: bool,
}

#[derive(Clone)]
pub(super) struct Row {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub folder: String,
    pub badges: Vec<String>,
    pub state: RowState,
    pub status: String,
    /// Why it waits or cannot start.
    pub reason: String,
    pub error: String,
    /// The containers of a Compose project row.
    pub members: Vec<(String, String, String)>,
    pub group: String,
    /// Names the row's own checkbox where a second one sits under it.
    pub toggle_label: Option<String>,
    pub choice: Option<Choice>,
}

impl Row {
    fn new(id: &str, label: String, status: &str, group: &str) -> Self {
        Self {
            id: id.to_owned(),
            label,
            detail: String::new(),
            folder: String::new(),
            badges: Vec::new(),
            state: RowState::Ready,
            status: status.to_owned(),
            reason: String::new(),
            error: String::new(),
            members: Vec::new(),
            group: group.to_owned(),
            toggle_label: None,
            choice: None,
        }
    }
}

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
        out.extend(docker_rows(&state.docker, errors, cx));
    }
    out.extend(
        state
            .agents
            .iter()
            .map(|item| agent_row(item, &agents, errors, cx)),
    );
    out
}

fn error_of(errors: &HashMap<String, String>, id: &str) -> String {
    errors.get(id).cloned().unwrap_or_default()
}

fn script_row(item: &RestoreItem, group: &str, errors: &HashMap<String, String>, cx: &App) -> Row {
    let mut row = Row::new(&item.run_id, item.script_name.clone(), &item.status, group);
    let mut badges = Vec::new();
    if item.kind == "smart" {
        badges.push(t(cx, common::SMART_SCRIPT_LABEL, &[]).to_string());
    }
    if !item.model.is_empty() {
        badges.push(item.model.clone());
    }
    if item.trigger == Trigger::SCHEDULED {
        badges.push(t(cx, automations::RUN_TRIGGER_SCHEDULED_LABEL, &[]).to_string());
    }
    if item.trigger == Trigger::MCP {
        badges.push(t(cx, automations::RUN_TRIGGER_MCP_LABEL, &[]).to_string());
    }
    if !item.task_title.is_empty() {
        let task = ("task", Arg::from(item.task_title.clone()));
        let words = if item.branch_label.is_empty() {
            t(cx, automations::RUN_TASK_ONLY_LABEL, &[task])
        } else {
            let branch = ("branch", Arg::from(item.branch_label.clone()));
            t(cx, automations::RUN_TASK_ON_BRANCH_LABEL, &[task, branch])
        };
        badges.push(words.to_string());
    }
    if item.resume {
        badges.push(t(cx, automations::RESTORE_RESUME_LABEL, &[]).to_string());
    }
    if !item.params.is_empty() {
        let count = i64::try_from(item.params.len()).unwrap_or(i64::MAX);
        let count = [("count", Arg::Count(count))];
        badges.push(t(cx, automations::RESTORE_PARAMS_LABEL, &count).to_string());
    }
    row.badges = badges;
    row.detail = item.command.clone();
    row.folder = item.cwd.clone();
    if item.status != "ready" {
        row.state = RowState::Unavailable;
        row.reason = item.reason.clone();
    }
    row.error = error_of(errors, &item.run_id);
    row
}

/// A container is one row; a Compose project is one row for all its containers.
fn docker_rows(state: &RestoreState, errors: &HashMap<String, String>, cx: &App) -> Vec<Row> {
    let group = t(cx, common::PRODUCT_DOCKER_LABEL, &[]).to_string();
    let waiting = t(cx, docker::RESTORE_DIALOG_WAITING_LABEL, &[]).to_string();
    let mut out: Vec<Row> = Vec::new();
    for item in &state.items {
        let own = || {
            let failed = errors.get(&item.id).unwrap_or(&item.error);
            (item.id.clone(), item.name.clone(), failed.clone())
        };
        if item.status == "back" || item.status == "gone" {
            let mut row = Row::new(&item.id, item.name.clone(), &item.status, &group);
            row.state = RowState::Unavailable;
            let reason = if item.status == "back" {
                docker::RESTORE_DIALOG_BACK_TITLE
            } else {
                docker::RESTORE_DIALOG_GONE_BODY
            };
            row.reason = t(cx, reason, &[]).to_string();
            out.push(row);
            continue;
        }
        let at = if item.compose_project.is_empty() {
            let mut row = Row::new(&item.id, item.name.clone(), &item.status, &group);
            row.detail = item.image.clone();
            row.error = own().2;
            out.push(row);
            out.len() - 1
        } else {
            let id = format!("project:{}", item.compose_project);
            let at = out.iter().position(|row| row.id == id).unwrap_or_else(|| {
                let name = [("name", Arg::from(item.compose_project.clone()))];
                let label = t(cx, docker::RESTORE_DIALOG_PROJECT_LABEL, &name).to_string();
                out.push(Row::new(&id, label, "restorable", &group));
                out.len() - 1
            });
            out[at].members.push(own());
            at
        };
        if item.status == "waiting" {
            out[at].state = RowState::Waiting;
            out[at].status = "waiting".to_owned();
            out[at].reason = waiting.clone();
        }
    }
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
    row.error = error_of(errors, &item.id);
    row.toggle_label = Some(t(cx, common::ACTION_RESUME_LABEL, &[]).to_string());
    row.choice = Some(Choice {
        label: t(cx, common::CONTINUE_LABEL, &[]).to_string(),
        required: item.r#continue == "required",
        default: item.continue_default,
    });
    row
}
