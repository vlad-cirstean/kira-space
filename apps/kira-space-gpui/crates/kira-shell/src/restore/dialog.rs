use gpui::{Context, IntoElement, Render, Window, div};
use kira_core::restore::{Confirmed, Picks, RestoreDialog, Row, Sheet, restore_dialog};
use kira_core::tabs::OpenTab;
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_wire::ade::AgentChoice;
use kira_wire::scriptruns::{RestoreChoice, RestoreItem};
use kira_wire::sessionrestore::{self, DockerChoice, State};

use super::RestoreHost;
use super::rows;

/// The tab of a restored run that has no terminal.
pub(super) fn run_tab(item: &RestoreItem, run_id: &str) -> OpenTab {
    OpenTab {
        kind: "script-run".into(),
        path: run_id.to_owned(),
        state: serde_json::json!({
            "scriptId": item.script_id,
            "taskId": item.task_id,
            "branchId": item.branch_id,
            "runId": run_id,
            "label": item.script_name,
        }),
        workspace_id: Some(super::WORKSPACE.into()),
        ..OpenTab::default()
    }
}

impl RestoreHost {
    /// What the chosen rows ask the backend to start.
    fn args(&self, state: &State, rows: &[Row], choice: &Confirmed) -> sessionrestore::Args {
        let chosen = |id: &str| choice.ids.iter().any(|c| c == id);
        let containers: Vec<String> = rows
            .iter()
            .filter(|row| chosen(&row.id))
            .flat_map(|row| {
                if !row.members.is_empty() {
                    row.members.iter().map(|m| m.0.clone()).collect()
                } else if state.docker.items.iter().any(|i| i.id == row.id) {
                    vec![row.id.clone()]
                } else {
                    Vec::new()
                }
            })
            .collect();
        sessionrestore::Args {
            scripts: state
                .scripts
                .iter()
                .filter(|item| chosen(&item.run_id))
                .map(|item| RestoreChoice {
                    run_id: item.run_id.clone(),
                    hash: item.hash.clone(),
                })
                .collect(),
            docker: (!containers.is_empty()).then(|| DockerChoice {
                engine_id: state.docker.engine_id.clone(),
                ids: containers,
            }),
            agents: rows
                .iter()
                .filter(|row| chosen(&row.id))
                .filter(|row| state.agents.iter().any(|a| a.id == row.id))
                .map(|row| AgentChoice {
                    id: row.id.clone(),
                    r#continue: choice.options.contains(&row.id),
                })
                .collect(),
        }
    }
}

impl RestoreDialog for RestoreHost {
    fn picks(&self) -> &Picks {
        &self.picks
    }

    fn picks_mut(&mut self) -> &mut Picks {
        &mut self.picks
    }

    fn confirm(&mut self, choice: Confirmed, cx: &mut Context<Self>) {
        let Some(state) = self.shown() else { return };
        let rows = rows::rows(state, &self.errors, cx);
        let args = self.args(state, &rows, &choice);
        self.submit(args, cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dismiss(cx);
    }
}

impl Render for RestoreHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(state) = self.shown() else {
            return div().into_any_element();
        };
        let rows = rows::rows(state, &self.errors, cx);
        let sheet = Sheet {
            title: t(cx, space::RESTORE_DIALOG_TITLE, &[]),
            description: t(cx, space::RESTORE_DIALOG_DESCRIPTION, &[]),
            dismiss_label: None,
            dismissing: false,
            rows: &rows,
            pending: self.pending,
            call_error: &self.call_error,
        };
        restore_dialog(self, sheet, cx)
    }
}
