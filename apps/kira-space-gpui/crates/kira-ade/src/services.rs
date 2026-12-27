//! The ADE view's side of the shared required-services ask.

use gpui::{AsyncApp, Context, WeakEntity};
use kira_core::view::agent_start::{self, ServiceNames};

use crate::plan::PlanView;

pub(crate) async fn ensure_services(
    view: &WeakEntity<PlanView>,
    task_id: &str,
    cx: &mut AsyncApp,
) -> bool {
    let Ok(gate) = view.update(cx, |this, _| this.gate.downgrade()) else {
        return false;
    };
    agent_start::ensure_services(&gate, task_id, cx).await
}

impl ServiceNames for PlanView {
    fn task_title(&self, task_id: &str, cx: &Context<Self>) -> String {
        self.model(cx)
            .and_then(|model| {
                model
                    .card(task_id)
                    .map(|(_, card)| card.default_title.clone())
            })
            .unwrap_or_default()
    }

    fn branch_name(&self, branch_id: &str, cx: &Context<Self>) -> Option<String> {
        self.board(cx).and_then(|board| {
            board
                .branches
                .iter()
                .find(|b| b.id == branch_id)
                .map(|b| b.name.clone())
        })
    }

    fn repo_name(&self, code_repo_id: &str, cx: &Context<Self>) -> String {
        PlanView::repo_name(self, code_repo_id, cx)
    }
}
