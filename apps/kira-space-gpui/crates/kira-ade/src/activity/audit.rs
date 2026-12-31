//! A database call or approval an agent made through Kira Studio. The backend masks literals.

use super::{entry_body, more_less};
use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_i18n::{Arg, Translator, format};
use kira_ui::controls::{BadgeVariant, CardVariant, badge, card, clamped, sized};
use kira_ui::controls::{InlineKind, inline_state};
use kira_ui::scale::{IconSize, Space};
use kira_ui::style::TextSize;
use kira_ui::{column, row};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{DbAuditApproval, DbAuditEntry};

use super::relative;
use crate::plan::PlanView;
use crate::text::keyed;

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
        let (words, variant) = status(&e.status);
        let chip = badge(SharedString::from(format!("ade-dbaudit-status-{}", e.id)))
            .variant(variant)
            .label(keyed(words, cx));
        let duration = e.duration_ms.map(|ms| {
            let translator = Translator::new(kira_core::clock::Clock::locale(cx).clone());
            format::duration(&translator, ms as f64)
        });
        let head = row(Space::S3)
            .flex_wrap()
            .min_w_0()
            .child(icon("database").sized(IconSize::Sm))
            .child(kira_ui::controls::muted(relative(e.started_at, cx)))
            .child(text(e.tool.clone()))
            .children((!e.connection_name.is_empty()).then(|| {
                kira_ui::controls::muted(e.connection_name.clone())
                    .min_w_0()
                    .truncate()
            }))
            .child(chip)
            .children(duration.map(kira_ui::controls::subtle))
            .child(kira_ui::spacer())
            .children(self.origin_session(&format!("audit-{}", e.id), task_id, &e.session_id, cx));
        let mut body = entry_body(head);
        if !e.error.is_empty() {
            body = body.child(mark(
                "ade-details-dbaudit-error",
                inline_state(InlineKind::Error)
                    .flush()
                    .child(div().min_w_0().child(text(e.error.clone()))),
            ));
        }
        if !e.statement.is_empty() {
            let tail = if e.statement_truncated { "…" } else { "" };
            let statement = mark(
                "ade-details-dbaudit-statement",
                sized(TextSize::Sm, format!("{}{tail}", e.statement)),
            );
            let key = format!("audit:{}", e.id);
            let expanded = self.panel.activity.expanded.contains(&key);
            let view = cx.weak_entity();
            let labels = more_less(cx);
            body = body.child(clamped(
                "ade-details-dbaudit-expand",
                SharedString::from(format!("ade-dbaudit-clamp-{}", e.id)),
                kira_ui::scale::STATEMENT_CLAMP,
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
                kira_ui::controls::subtle(words),
            ));
        } else if !e.summary.is_empty() {
            body = body.child(kira_ui::controls::muted_sm(e.summary.clone()).truncate());
        }
        for a in &e.approvals {
            body = body.child(self.approval(a, cx));
        }
        card(CardVariant::Inset)
            .testid("ade-details-dbaudit-entry")
            .child(body)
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
        let mut body = column(Space::S1).child(
            kira_ui::row(Space::S4)
                .child(icon("shield").sized(IconSize::Xs))
                .child(name)
                .child(outcome),
        );
        if exemption && !a.exemption_limits.is_empty() {
            let limits = a
                .exemption_limits
                .iter()
                .map(|l| format!("{} {}", l.name, l.threshold))
                .collect::<Vec<_>>()
                .join(", ");
            let limits = [("limits", Arg::Text(limits))];
            let words = t(cx, space::ADE_DETAILS_DB_AUDIT_LIMITS_LABEL, &limits);
            body = body.child(kira_ui::controls::subtle(words));
        }
        if exemption && !a.exemption_reason.is_empty() {
            let reason = [("reason", Arg::Text(a.exemption_reason.clone()))];
            let words = t(cx, space::ADE_DETAILS_DB_AUDIT_REASON_LABEL, &reason);
            body = body.child(kira_ui::controls::subtle(words));
        }
        mark("ade-details-dbaudit-approval", body)
            .data("outcome", a.outcome.clone())
            .data("subject", a.subject.clone())
            .into_any_element()
    }
}
