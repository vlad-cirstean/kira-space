//! The Explain button and the pre-run check a connection may ask for. The engine composes, runs
//! and parses every `EXPLAIN`.

use std::rc::Rc;

use gpui::{Context, IntoElement as _, ParentElement as _, SharedString};
use kira_core::settings::SettingsStore;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::Connections;
use kira_studio::sql::{SqlDialect, is_explainable};
use kira_studio::view_op::new_op_id;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::{mark, text};
use kira_wire::bridge::{CONSOLE_SERVICE_EXPLAIN, ConsoleExplainArgs, ConsoleExplainResult};
use kira_wire::queryplan::Plan;

use super::ConsoleView;
use super::plan::rows_line;
use crate::console::run::{Body, PlanResult, run_statement};
use crate::view::say;

/// A pasted long script must not become as many `EXPLAIN`s.
const MAX_STATEMENTS: usize = 10;

/// What the pre-run check found.
pub(crate) enum Warning {
    /// Each explained statement with its plan, and the one the strip names.
    Plans {
        plans: Vec<(String, Plan)>,
        worst: usize,
    },
    /// A plan was over the parse limit, so whether it would warn is unknown.
    Truncated,
}

fn flagged(plan: &Plan) -> bool {
    plan.over_threshold || plan.issues.iter().any(|i| i.severity == "warn")
}

/// The flagged plan reading the most rows, else the first flagged.
fn worst(plans: &[(String, Plan)]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (at, (_, plan)) in plans.iter().enumerate() {
        if !flagged(plan) {
            continue;
        }
        let rows = plan.estimated_rows_read.unwrap_or(-1.0);
        if best.is_none_or(|(_, most)| rows > most) {
            best = Some((at, rows));
        }
    }
    best.map(|(at, _)| at)
}

impl ConsoleView {
    /// The connection's own threshold, else the app default, as the agent gate resolves it.
    fn threshold_rows(&self, cx: &mut gpui::App) -> i64 {
        let connections = Connections::shared(cx);
        let own = connections
            .read(cx)
            .record(&self.connection_id)
            .map(|c| c.explain_threshold_rows)
            .filter(|&rows| rows > 0);
        own.unwrap_or_else(|| SettingsStore::get(cx).advanced.expensive_query_rows)
    }

    /// The statement Explain takes, when it takes one.
    pub(super) fn explainable(&self, cx: &gpui::App) -> Option<String> {
        let editor = self.editor.read(cx);
        run_statement(&editor.text(cx), editor.cursor(cx), &self.kind)
            .filter(|statement| is_explainable(statement))
    }

    /// Asked on every draw, so a long script is split once per edit and caret move.
    pub(super) fn can_explain(&mut self, cx: &gpui::App) -> bool {
        let editor = self.editor.read(cx);
        let (text, cursor) = (editor.text(cx), editor.cursor(cx));
        match &self.can_explain {
            Some((seen, at, can)) if *at == cursor && *seen == text => *can,
            _ => {
                let can = self.explainable(cx).is_some();
                self.can_explain = Some((text, cursor, can));
                can
            }
        }
    }

    pub(super) fn explains(&self) -> bool {
        SqlDialect::of_kind(&self.kind).is_some()
    }

    fn explain_call(
        &self,
        op_id: String,
        statements: Vec<String>,
        threshold_rows: i64,
        cx: &mut Context<Self>,
    ) -> impl Future<Output = Result<ConsoleExplainResult, String>> + use<> {
        let args = ConsoleExplainArgs {
            op_id,
            tab_id: Some(self.tab_id.clone()),
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            statements,
            threshold_rows,
        };
        let call = client::call(CONSOLE_SERVICE_EXPLAIN, (args,), cx);
        async move { call.wait().await.map_err(|e| error_text(&e)) }
    }

    fn show_plan(
        &mut self,
        statement: String,
        plan: Plan,
        threshold_rows: i64,
        cx: &mut Context<Self>,
    ) {
        let result = PlanResult {
            plan,
            statement,
            threshold_rows,
        };
        let body = Body::Plan(Rc::new(result));
        self.run.results.push(vec![body], self.new_result_set);
        self.show_active(cx);
    }

    pub(super) fn explain(&mut self, cx: &mut Context<Self>) {
        if self.busy() || !self.explains() {
            return;
        }
        let Some(statement) = self.explainable(cx) else {
            return;
        };
        self.explain_error = None;
        self.with_connection(
            move |view, cx| {
                let op_id = view.run.begin();
                let threshold_rows = view.threshold_rows(cx);
                let call =
                    view.explain_call(op_id.clone(), vec![statement.clone()], threshold_rows, cx);
                view.checking = Some(cx.spawn(async move |this, cx| {
                    let reply = call.await;
                    this.update(cx, |view, cx| {
                        if !view.run.finish(&op_id) {
                            return;
                        }
                        match reply {
                            Ok(result) if result.truncated => {
                                let body = say(studio::CONSOLE_PLAN_TOO_LARGE_ERROR, cx);
                                view.explain_error = Some(body.to_string());
                            }
                            Ok(result) => {
                                if let Some(plan) = result.plans.into_iter().next() {
                                    view.show_plan(statement, plan, threshold_rows, cx);
                                }
                            }
                            Err(error) => view.explain_error = Some(error),
                        }
                        cx.notify();
                    })
                    .ok();
                }));
                cx.notify();
            },
            cx,
        );
    }

    /// Explains `statements` ahead of the run `op_id`, then sends it. A failed `EXPLAIN` never
    /// blocks the run: warn, never refuse.
    pub(super) fn check_then_send(
        &mut self,
        op_id: String,
        statements: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let asked = Connections::shared(cx)
            .read(cx)
            .record(&self.connection_id)
            .is_some_and(|c| c.auto_explain);
        let explained: Vec<String> = statements
            .iter()
            .filter(|s| is_explainable(s))
            .cloned()
            .collect();
        if !asked || !self.explains() || explained.is_empty() || explained.len() > MAX_STATEMENTS {
            return self.send(op_id, statements, cx);
        }
        let explain_op = new_op_id();
        self.explain_op = Some(explain_op.clone());
        let threshold_rows = self.threshold_rows(cx);
        let call = self.explain_call(explain_op, explained.clone(), threshold_rows, cx);
        self.checking = Some(cx.spawn(async move |this, cx| {
            let reply = call.await;
            this.update(cx, |view, cx| {
                view.explain_op = None;
                if !view.run.awaits(&op_id) {
                    return;
                }
                view.warning = reply.ok().and_then(|result| {
                    if result.truncated {
                        return Some(Warning::Truncated);
                    }
                    let plans: Vec<(String, Plan)> =
                        explained.into_iter().zip(result.plans).collect();
                    worst(&plans).map(|worst| Warning::Plans { plans, worst })
                });
                view.send(op_id, statements, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    /// The plan the strip names, shown without a second round trip.
    fn show_warned_plan(&mut self, cx: &mut Context<Self>) {
        let Some(Warning::Plans { plans, worst }) = &self.warning else {
            return;
        };
        let Some((statement, plan)) = plans.get(*worst).cloned() else {
            return;
        };
        let threshold_rows = self.threshold_rows(cx);
        self.show_plan(statement, plan, threshold_rows, cx);
        cx.notify();
    }

    pub(super) fn warning_strip(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let message: SharedString = match self.warning.as_ref()? {
            Warning::Truncated => say(studio::CONSOLE_AUTO_EXPLAIN_TRUNCATED_BODY, cx),
            Warning::Plans { plans, worst } => {
                let (_, plan) = plans.get(*worst)?;
                let mut parts = Vec::new();
                parts.extend(plan.estimated_rows_read.map(|rows| rows_line(rows, cx)));
                let first = plan.issues.iter().find(|i| i.severity == "warn");
                parts.extend(first.map(|i| i.message.clone()));
                if parts.is_empty() {
                    say(studio::CONSOLE_AUTO_EXPLAIN_EXPENSIVE_STATUS, cx)
                } else {
                    parts.join(" · ").into()
                }
            }
        };
        let planned = matches!(self.warning, Some(Warning::Plans { .. }));
        let show = planned.then(|| {
            let view = cx.entity();
            action_button("console-auto-explain-show-plan")
                .label(say(studio::CONSOLE_AUTO_EXPLAIN_SHOW_PLAN_LABEL, cx))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |_, cx| view.update(cx, |view, cx| view.show_warned_plan(cx)))
        });
        let strip = alert(AlertVariant::Warn)
            .strip(true)
            .child(text(message))
            .children(show);
        Some(mark("console-auto-explain", strip).into_any_element())
    }
}
