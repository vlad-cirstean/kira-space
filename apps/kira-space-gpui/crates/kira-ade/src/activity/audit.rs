//! A database call or approval an agent made through Kira Studio. The backend masks literals.

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Arg, Translator, format};
use kira_ui::controls::{BadgeVariant, badge, clamped};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{DbAuditApproval, DbAuditEntry};

use super::relative;
use crate::plan::PlanView;
use crate::text::keyed;

/// Two lines of the small text.
const STATEMENT_CLAMP: f32 = 34.;

fn status(status: &str) -> (&'static str, BadgeVariant) {
    match status {
        "running" => ("common.state.running.status", BadgeVariant::Info),
        "ok" => ("common.done.status", BadgeVariant::Ok),
        "error" => ("common.state.failed.status", BadgeVariant::Error),
        "refused" => (
            "space.ade.details.dbAudit.refused.status",
            BadgeVariant::Warn,
        ),
        _ => ("common.cancelled.status", BadgeVariant::Default),
    }
}

fn outcome(outcome: &str) -> (&'static str, BadgeVariant) {
    match outcome {
        "approved" => (
            "space.ade.details.dbAudit.accepted.status",
            BadgeVariant::Ok,
        ),
        "denied" => (
            "space.ade.details.dbAudit.denied.status",
            BadgeVariant::Error,
        ),
        "timedOut" => (
            "space.ade.details.dbAudit.timedOut.status",
            BadgeVariant::Warn,
        ),
        "pending" => ("common.state.pending.status", BadgeVariant::Warn),
        _ => (
            "space.ade.details.dbAudit.unanswered.status",
            BadgeVariant::Warn,
        ),
    }
}

fn subject(subject: &str) -> Option<&'static str> {
    Some(match subject {
        "db.query" => "space.ade.details.dbAudit.subjectQuery.label",
        "db.response" | "kube.response" | "exec.response" => {
            "space.ade.details.dbAudit.subjectResponse.label"
        }
        "db.exemption" => "space.ade.details.dbAudit.subjectExemption.label",
        "kube.read" => "space.ade.details.dbAudit.subjectKube.label",
        "script.run" => "space.ade.details.dbAudit.subjectScript.label",
        "api.request" => "space.ade.details.dbAudit.subjectApi.label",
        "api.response" => "space.ade.details.dbAudit.subjectApiResponse.label",
        "exec.run" => "common.field.command.label",
        _ => return None,
    })
}

impl PlanView {
    pub(super) fn audit_entry(
        &self,
        e: &DbAuditEntry,
        task_id: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = colours::FG_MUTED.hsla();
        let subtle = colours::FG_SUBTLE.hsla();
        let (words, variant) = status(&e.status);
        let chip = badge(SharedString::from(format!("ade-dbaudit-status-{}", e.id)))
            .variant(variant)
            .label(keyed(words, cx));
        let duration = e.duration_ms.map(|ms| {
            let translator = Translator::new(kira_core::clock::Clock::locale(cx).clone());
            format::duration(&translator, ms as f64)
        });
        let head = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap_2()
            .child(icon("database").size(13.))
            .child(
                div()
                    .text_color(muted)
                    .child(text(relative(e.started_at, cx))),
            )
            .child(text(e.tool.clone()))
            .children((!e.connection_name.is_empty()).then(|| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(muted)
                    .child(text(e.connection_name.clone()))
            }))
            .child(chip)
            .children(duration.map(|d| div().text_color(subtle).child(text(d))))
            .child(div().flex_1())
            .children(self.origin_session(&format!("audit-{}", e.id), task_id, &e.session_id, cx));
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap_1()
            .px(gpui::px(10.))
            .py(gpui::px(lengths::S_4))
            .radius()
            .bg(colours::BG_INPUT.hsla())
            .child(head);
        if !e.error.is_empty() {
            body = body.child(mark(
                "ade-details-dbaudit-error",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(e.error.clone())),
            ));
        }
        if !e.statement.is_empty() {
            let tail = if e.statement_truncated { "…" } else { "" };
            let statement = mark(
                "ade-details-dbaudit-statement",
                div()
                    .text_scale(TextSize::Sm)
                    .child(text(format!("{}{tail}", e.statement))),
            );
            let key = format!("audit:{}", e.id);
            let expanded = self.panel.activity.expanded.contains(&key);
            let view = cx.weak_entity();
            let labels = (
                t(cx, common::ACTION_SHOW_MORE_LABEL, &[]).into(),
                t(cx, common::ACTION_SHOW_LESS_LABEL, &[]).into(),
            );
            body = body.child(clamped(
                "ade-details-dbaudit-expand",
                SharedString::from(format!("ade-dbaudit-clamp-{}", e.id)),
                STATEMENT_CLAMP,
                expanded,
                labels,
                statement,
                move |_, cx| {
                    view.update(cx, |this, cx| {
                        let expanded = &mut this.panel.activity.expanded;
                        if !expanded.remove(&key) {
                            expanded.insert(key.clone());
                        }
                        cx.notify();
                    })
                    .ok();
                },
            ));
        } else if e.statement_withheld {
            let count = [("count", Arg::Count(e.statement_len))];
            let words = t(cx, space::ADE_DETAILS_DB_AUDIT_WITHHELD_BODY, &count);
            body = body.child(mark(
                "ade-details-dbaudit-withheld",
                div().text_color(subtle).child(text(words)),
            ));
        } else if !e.summary.is_empty() {
            body = body.child(
                div()
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .text_color(muted)
                    .child(text(e.summary.clone())),
            );
        }
        for a in &e.approvals {
            body = body.child(self.approval(a, cx));
        }
        mark("ade-details-dbaudit-entry", body)
            .data("kind", "audit")
            .data("status", e.status.clone())
            .into_any_element()
    }

    fn approval(&self, a: &DbAuditApproval, cx: &mut Context<Self>) -> AnyElement {
        let exemption = a.subject == "db.exemption";
        let label = subject(&a.subject).map_or_else(|| a.subject.clone(), |key| keyed(key, cx));
        let (words, variant) = outcome(&a.outcome);
        let outcome = badge(SharedString::from(format!("ade-dbaudit-outcome-{}", a.id)))
            .variant(variant)
            .label(keyed(words, cx));
        let name = if exemption {
            badge(SharedString::from(format!("ade-dbaudit-subject-{}", a.id)))
                .label(label)
                .into_any_element()
        } else {
            div().child(text(label)).into_any_element()
        };
        let mut body = div().flex().flex_col().gap_0p5().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon("shield").size(12.))
                .child(name)
                .child(outcome),
        );
        let subtle = colours::FG_SUBTLE.hsla();
        if exemption && !a.exemption_limits.is_empty() {
            let limits = a
                .exemption_limits
                .iter()
                .map(|l| format!("{} {}", l.name, l.threshold))
                .collect::<Vec<_>>()
                .join(", ");
            let limits = [("limits", Arg::Text(limits))];
            let words = t(cx, space::ADE_DETAILS_DB_AUDIT_LIMITS_LABEL, &limits);
            body = body.child(div().text_color(subtle).child(text(words)));
        }
        if exemption && !a.exemption_reason.is_empty() {
            let reason = [("reason", Arg::Text(a.exemption_reason.clone()))];
            let words = t(cx, space::ADE_DETAILS_DB_AUDIT_REASON_LABEL, &reason);
            body = body.child(div().text_color(subtle).child(text(words)));
        }
        mark("ade-details-dbaudit-approval", body)
            .data("outcome", a.outcome.clone())
            .data("subject", a.subject.clone())
            .into_any_element()
    }
}
