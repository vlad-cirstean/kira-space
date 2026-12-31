//! The task's sandbox as a card chip, with its settings, enforcement and denial in a popover.

use gpui::{AnyElement, App, Context, IntoElement, ParentElement as _};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::column;
use kira_ui::controls::muted;
use kira_ui::controls::{
    AlertVariant, BadgeVariant, ButtonSize, ButtonVariant, KeyValueColumns, KeyValueDensity,
    action_button, alert, badge, error_alert, key_value_list,
};
use kira_ui::overlay::point_popover;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use kira_ui::{mark, text};
use kira_wire::adewire::{AckSandboxDenialArgs, Board, Task};
use kira_wire::bridge;
use std::cell::Cell;
use std::rc::Rc;

use super::PlanView;
use crate::activity::relative;

struct Chip {
    label: String,
    /// `advisory` when any active setting is only asked of the agent.
    coverage: &'static str,
    /// Setting, value and coverage (none for a setting that is not active).
    rows: Vec<(String, String, Option<String>)>,
}

/// `None` when the access is off and no denial stands. A missing coverage counts as advisory.
fn chip(task: &Task, board: &Board, cx: &App) -> Option<Chip> {
    let sandbox = &task.sandbox;
    let off = sandbox.access.is_empty() || sandbox.access == "off";
    if off && task.sandbox_denial.is_none() {
        return None;
    }
    let coverage = &board.sandbox_coverage;
    let enforced = |c: &str| c == "enforced";
    let network_on = sandbox.network == "on";
    let advisory = !enforced(&coverage.access)
        || (!network_on && !enforced(&coverage.network))
        || (sandbox.harden && !enforced(&coverage.harden));
    let word = |c: &str| {
        let key = if enforced(c) {
            space::ADE_SANDBOX_COVERAGE_ENFORCED_LABEL
        } else {
            space::ADE_SANDBOX_COVERAGE_ADVISORY_LABEL
        };
        t(cx, key, &[])
    };
    let access = match sandbox.access.as_str() {
        "read" => t(cx, space::ADE_TASK_LAUNCH_SANDBOX_READ_LABEL, &[]),
        "write" => t(cx, space::ADE_TASK_LAUNCH_SANDBOX_WRITE_LABEL, &[]),
        _ => t(cx, common::OFF_STATUS, &[]),
    };
    let allowlist = sandbox.network == "allowlist";
    let net = if allowlist {
        let count = i64::try_from(sandbox.hosts.len()).unwrap_or(i64::MAX);
        Some(t(
            cx,
            space::ADE_SANDBOX_CHIP_HOSTS_LABEL,
            &[("count", Arg::Count(count))],
        ))
    } else if network_on {
        None
    } else {
        Some(t(cx, space::ADE_SANDBOX_CHIP_NO_NETWORK_LABEL, &[]))
    };
    let network = if network_on {
        t(cx, space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_ON_LABEL, &[])
    } else if allowlist && !sandbox.hosts.is_empty() {
        sandbox.hosts.join(", ")
    } else {
        t(cx, space::ADE_TASK_LAUNCH_SANDBOX_NETWORK_OFF_LABEL, &[])
    };
    let harden_value = if sandbox.harden {
        common::ON_STATUS
    } else {
        common::OFF_STATUS
    };
    let harden = t(cx, harden_value, &[]);
    let parts = [
        Some(access.clone()),
        net,
        advisory.then(|| t(cx, space::ADE_SANDBOX_CHIP_ADVISORY_LABEL, &[])),
    ];
    Some(Chip {
        label: parts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
        coverage: if advisory { "advisory" } else { "enforced" },
        rows: vec![
            (
                t(cx, space::ADE_SANDBOX_ROWS_ACCESS_LABEL, &[]),
                access,
                Some(word(&coverage.access)),
            ),
            (
                t(cx, common::FIELD_NETWORK_LABEL, &[]),
                network,
                (!network_on).then(|| word(&coverage.network)),
            ),
            (
                t(cx, space::ADE_SANDBOX_ROWS_HARDEN_LABEL, &[]),
                harden,
                sandbox.harden.then(|| word(&coverage.harden)),
            ),
        ],
    })
}

impl PlanView {
    pub(super) fn sandbox_chip(&self, task_id: &str, cx: &Context<Self>) -> Option<AnyElement> {
        let board = self.board(cx)?;
        let task = board.tasks.iter().find(|task| task.id == task_id)?;
        let model = chip(task, &board, cx)?;
        let denied = task.sandbox_denial.is_some();
        let mut content = badge("ade-sandbox-chip")
            .variant(if denied {
                BadgeVariant::Warn
            } else {
                BadgeVariant::Default
            })
            .icon("shield")
            .truncate(true)
            .attr("access", task.sandbox.access.clone())
            .attr("network", task.sandbox.network.clone())
            .attr("coverage", model.coverage)
            .label(model.label.clone());
        if denied {
            content = content.attr("denied", "true");
        }
        let name = t(
            cx,
            space::ADE_SANDBOX_CHIP_ARIA,
            &[("value", Arg::Text(model.label))],
        );
        let view = cx.entity();
        let id = task_id.to_string();
        let button = action_button("ade-sandbox-chip-button")
            .focus_key(format!("ade-sandbox-{task_id}"))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Inline)
            .name(name)
            .content(content)
            .on_press_at(move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    this.sandbox_ack.reset();
                    this.sandbox_popover_at = Some((id.clone(), bounds));
                    cx.notify();
                });
            });
        Some(button.into_any_element())
    }

    pub(super) fn sandbox_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (task_id, button) = self.sandbox_popover_at.clone()?;
        let board = self.board(cx)?;
        let task = board.tasks.iter().find(|task| task.id == task_id)?;
        let model = chip(task, &board, cx)?;
        let denial = task.sandbox_denial.as_ref().map(|denial| {
            let line = t(
                cx,
                space::ADE_TIMELINE_KIND_SANDBOX_DENIED_LABEL,
                &[
                    ("op", Arg::Text(denial.op.clone())),
                    ("target", Arg::Text(denial.target.clone())),
                ],
            );
            let body = column(Space::S2)
                .child(text(line))
                .child(muted(relative(denial.at, cx)));
            mark("ade-sandbox-denial", alert(AlertVariant::Warn).child(body))
        });
        let rows = model.rows.into_iter().flat_map(|(key, value, coverage)| {
            let enforced = coverage.map(|word| (String::new(), word));
            [Some((key, value)), enforced].into_iter().flatten()
        });
        let ack_error = self.sandbox_ack.error().map(ToString::to_string);
        let error = error_alert("ade-sandbox-ack-error", ack_error);
        let ack = task.sandbox_denial.is_some().then(|| {
            let view = cx.entity();
            let id = task_id.clone();
            action_button("ade-sandbox-ack")
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .label(t(cx, space::ADE_NEEDS_ACTION_ACKNOWLEDGE_LABEL, &[]))
                .pending(self.sandbox_ack.pending())
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.acknowledge_denial(&id, cx));
                })
        });
        let exec = mark(
            "ade-sandbox-exec-note",
            muted(t(cx, space::ADE_SANDBOX_EXEC_NOTE_BODY, &[])),
        );
        let body = column(Space::S4)
            .pad(Space::S4)
            .children(denial)
            .child(key_value_list(
                KeyValueDensity::Compact,
                KeyValueColumns::Fixed,
                rows,
            ))
            .child(exec)
            .child(muted(t(cx, space::ADE_SANDBOX_RESTART_HINT_BODY, &[])))
            .children(error)
            .children(ack);
        let view = cx.entity();
        Some(
            point_popover("ade-sandbox-popover", button.bottom_left())
                .toggle(Rc::new(Cell::new(button)))
                .width(f32::from(Width::W80.px()))
                .on_close(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.sandbox_popover_at = None;
                        cx.notify();
                    });
                })
                .child(body)
                .into_any_element(),
        )
    }

    fn acknowledge_denial(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let args = AckSandboxDenialArgs {
            task_id: task_id.to_string(),
        };
        let asked = task_id.to_string();
        self.sandbox_ack.run(
            cx,
            |this: &mut Self| &mut this.sandbox_ack,
            move |cx| client::call(bridge::ADE_TASK_SERVICE_ACK_SANDBOX_DENIAL, (args,), cx).wait(),
            move |(), this, cx| {
                // Another task's popover stays.
                if this
                    .sandbox_popover_at
                    .as_ref()
                    .is_some_and(|(id, _)| *id == asked)
                {
                    this.sandbox_popover_at = None;
                    cx.notify();
                }
            },
        );
        cx.notify();
    }
}
