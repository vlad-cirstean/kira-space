//! The ask before a start whose repositories need services Kira does not run.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AsyncApp, Context, IntoElement as _, ParentElement as _, Styled as _, Subscription,
    WeakEntity, div,
};
use kira_core::text::t;
use kira_core::windows::Done;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{RequiredService, RequiredServices, TaskArgs};
use kira_wire::bridge;

use crate::plan::PlanView;

/// The open ask. Dropping it cancels the start.
pub(crate) struct Gate {
    task_id: String,
    services: Option<Query<RequiredServices>>,
    proceed: Rc<Cell<bool>>,
    answered: Done,
    _changed: Option<Subscription>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.answered.finish();
    }
}

fn needs_start(service: &RequiredService) -> bool {
    matches!(service.state.as_str(), "stopped" | "invalid")
}

/// `true` to go on with the start. A failed read of the services never blocks it.
pub(crate) async fn ensure_services(
    view: &WeakEntity<PlanView>,
    task_id: &str,
    cx: &mut AsyncApp,
) -> bool {
    let skipped = view
        .update(cx, |this, _| this.gate_skipped.contains(task_id))
        .unwrap_or(true);
    if task_id.is_empty() || skipped {
        return true;
    }
    let args = TaskArgs {
        task_id: task_id.to_string(),
    };
    let call =
        cx.update(|cx| client::call(bridge::ADE_TASK_SERVICE_REQUIRED_SERVICES, (args,), cx));
    let Ok(found) = call.wait().await else {
        return true;
    };
    if !found.items.iter().any(needs_start) {
        return true;
    }
    let Ok((proceed, answered)) = view.update(cx, |this, cx| this.open_gate(task_id, cx)) else {
        return false;
    };
    answered.await;
    proceed.get()
}

impl PlanView {
    /// A second ask replaces the open one.
    fn open_gate(&mut self, task_id: &str, cx: &mut Context<Self>) -> (Rc<Cell<bool>>, Done) {
        let method: kira_wire::Method<(TaskArgs,), RequiredServices> =
            bridge::ADE_TASK_SERVICE_REQUIRED_SERVICES;
        let args = (TaskArgs {
            task_id: task_id.to_string(),
        },);
        let services = Key::new(method, &args)
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let changed = services.as_ref().map(|query| query.observe(cx));
        let (proceed, answered) = (Rc::new(Cell::new(false)), Done::new());
        self.gate = Some(Gate {
            task_id: task_id.to_string(),
            services,
            proceed: proceed.clone(),
            answered: answered.clone(),
            _changed: changed,
        });
        cx.notify();
        (proceed, answered)
    }

    fn close_gate(&mut self, cx: &mut Context<Self>) {
        self.gate = None;
        cx.notify();
    }

    /// The start goes on; this task is not asked about missing services again.
    fn pass_gate(&mut self, cx: &mut Context<Self>) {
        let Some(gate) = &self.gate else {
            return;
        };
        let missing = gate.services.as_ref().is_some_and(|query| {
            query
                .state(cx)
                .data
                .is_some_and(|found| found.items.iter().any(needs_start))
        });
        if missing {
            self.gate_skipped.insert(gate.task_id.clone());
        }
        gate.proceed.set(true);
        self.close_gate(cx);
    }

    fn gate_row(&self, service: &RequiredService, cx: &Context<Self>) -> AnyElement {
        let (tone, status) = match service.state.as_str() {
            "running" => (BadgeVariant::Ok, common::STATE_RUNNING_STATUS),
            "stopped" => (
                BadgeVariant::Warn,
                space::ADE_SERVICES_GATE_STATE_STOPPED_STATUS,
            ),
            "noWorktree" => (
                BadgeVariant::Default,
                space::ADE_SERVICES_GATE_STATE_NO_WORKTREE_STATUS,
            ),
            _ => (
                BadgeVariant::Error,
                space::ADE_SERVICES_GATE_STATE_INVALID_STATUS,
            ),
        };
        let branch = self
            .board(cx)
            .and_then(|board| {
                board
                    .branches
                    .into_iter()
                    .find(|branch| branch.id == service.branch_id)
            })
            .map(|branch| branch.name);
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .child(text(self.repo_name(&service.code_repo_id, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(service.script.clone())),
            )
            .children(branch.map(|name| {
                div()
                    .truncate()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(name))
            }))
            .child(
                badge("ade-services-gate-state")
                    .variant(tone)
                    .label(t(cx, status, &[])),
            );
        let mut row = div().flex().flex_col().gap_1().child(head);
        if service.state == "invalid" {
            let params = [
                ("script", Arg::Text(service.script.clone())),
                ("reason", Arg::Text(service.problem.clone())),
            ];
            let line = t(cx, space::ADE_SERVICES_GATE_STATE_INVALID_ERROR, &params);
            row = row.child(div().text_color(colours::ERROR.hsla()).child(text(line)));
        }
        mark("ade-services-gate-row", row)
            .data("run-state", service.state.clone())
            .into_any_element()
    }

    pub(crate) fn services_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let gate = self.gate.as_ref()?;
        let items = gate
            .services
            .as_ref()
            .and_then(|query| query.state(cx).data.map(|found| found.items.clone()))
            .unwrap_or_default();
        let title = self
            .model(cx)
            .and_then(|model| {
                model
                    .card(&gate.task_id)
                    .map(|(_, card)| card.default_title.clone())
            })
            .unwrap_or_default();
        let hint = if !items.is_empty() && !items.iter().any(needs_start) {
            space::ADE_SERVICES_GATE_ALL_RUNNING_HINT
        } else {
            space::ADE_SERVICES_GATE_ONLY_HINT
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(text(t(
                cx,
                space::ADE_SERVICES_GATE_BODY,
                &[("task", Arg::Text(title))],
            )))
            .children(items.iter().map(|service| self.gate_row(service, cx)))
            .child(mark(
                "ade-services-gate-hint",
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, hint, &[]))),
            ));
        let (close, pass) = (cx.entity(), cx.entity());
        let button = action_button("ade-services-gate-continue")
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::KiraLg)
            .label(t(cx, common::CONTINUE_LABEL, &[]))
            .on_press(move |_, cx| pass.update(cx, |this, cx| this.pass_gate(cx)));
        let shell = dialog(
            "ade-services-gate",
            t(cx, common::REQUIRED_SERVICES_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Sm)
        .top(self.is_top(&self.gate_layer, cx))
        .on_close(move |_, cx| close.update(cx, |this, cx| this.close_gate(cx)))
        .body(body)
        .footer(div().flex().w_full().justify_end().child(button));
        Some(shell.into_any_element())
    }
}
