//! A task's script runs: the chip of its card and the list in its panel header.

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use kira_core::actions::{Actions, OpenRun, RevealTerminal, RunAction, RunVerb};
use kira_core::clock::Clock;
use kira_core::runs::{RunList, elapsed_text, mark_seen, seen_runs, state_label, state_variant};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::overlay::tooltip::tooltip_of;
use kira_ui::overlay::tooltip_card;
use kira_ui::scale::{Extent, IconSize, Space};
use kira_ui::scroll::ScrollThumbs as _;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::scriptruns::Run;

use crate::plan::PlanView;

/// Shows the run: its tab for a smart script, else the terminal it runs in.
fn open(run: &Run, window: &mut gpui::Window, cx: &mut App) {
    mark_seen(&run.id, cx);
    let window = window.window_handle();
    if run.kind == "smart" {
        let open = OpenRun {
            run_id: run.id.clone(),
            label: run.script_name.clone(),
        };
        Actions::run(open, window, cx);
    } else if !run.terminal_id.is_empty() {
        let terminal_id = run.terminal_id.clone();
        Actions::run(RevealTerminal { terminal_id }, window, cx);
    }
}

/// The newest running run of the task, else the newest failed or blocked one not yet opened.
fn chip_run(task_id: &str, cx: &App) -> Option<Run> {
    let runs = RunList::try_shared(cx)?.read(cx).newest_first(cx);
    let mut mine = runs.into_iter().filter(|r| r.task_id == task_id);
    let seen = seen_runs(cx);
    let mut wants_look = None;
    let running = mine.find(|r| {
        if wants_look.is_none()
            && (r.state == "failed" || r.state == "blocked")
            && !seen.contains(&r.id)
        {
            wants_look = Some(r.clone());
        }
        r.state == "running"
    });
    running.or(wants_look)
}

impl PlanView {
    pub(crate) fn automation_chip(&self, task_id: &str, cx: &App) -> Option<AnyElement> {
        let run = chip_run(task_id, cx)?;
        let name = run.script_name.clone();
        let label = match run.state.as_str() {
            "failed" => t(
                cx,
                space::COMMON_NAME_FAILED_LABEL,
                &[("name", name.clone().into())],
            ),
            "blocked" => t(
                cx,
                space::ADE_AUTOMATION_CHIP_BLOCKED_LABEL,
                &[("name", name.clone().into())],
            ),
            _ => name.clone(),
        };
        let reason = run.outcome.as_ref().map(|o| {
            if o.reason.is_empty() {
                o.summary.clone()
            } else {
                o.reason.clone()
            }
        });
        let mut tip = tooltip_card(name).row(t(cx, common::FIELD_STATUS_LABEL, &[]), label.clone());
        if let Some(reason) = reason.filter(|r| !r.is_empty()) {
            tip = tip.hint(reason);
        }
        let elapsed =
            (run.state == "running").then(|| elapsed_text(&run, Clock::now(cx).as_millisecond()));
        let state = run.state.clone();
        let chip = badge(SharedString::from(format!("ade-automation-name-{task_id}")))
            .variant(state_variant(&run.state))
            .label(label);
        let body = div()
            .id(SharedString::from(format!("ade-automation-chip-{task_id}")))
            .role(Role::Button)
            .flex()
            .flex_none()
            .items_center()
            .gap_by(Space::S2)
            .cursor_pointer()
            .tooltip(tooltip_of(tip))
            .children((run.kind == "smart").then(|| icon("sparkle").sized(IconSize::Xs)))
            .child(chip)
            .children(elapsed.map(|elapsed| {
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(elapsed))
            }))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                open(&run, window, cx);
            });
        Some(
            mark("ade-automation-chip", body)
                .data("run-state", state)
                .into_any_element(),
        )
    }

    fn toggle_run(&mut self, run_id: &str, cx: &mut Context<Self>) {
        mark_seen(run_id, cx);
        let shown = self.expanded_run.take();
        self.expanded_run = (shown.as_deref() != Some(run_id)).then(|| run_id.to_owned());
        cx.notify();
    }

    /// Nothing while the task has no runs.
    pub(crate) fn automations_block(
        &self,
        task_id: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut runs = RunList::try_shared(cx)?.read(cx).newest_first(cx);
        runs.retain(|r| r.task_id == task_id);
        if runs.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = runs.into_iter().map(|r| self.run_row(r, cx)).collect();
        let heading = div()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(t(cx, common::SCRIPT_RUNS_LABEL, &[])));
        let list = div()
            .id("ade-automations-list")
            .flex()
            .flex_col()
            .gap_by(Space::S2)
            .max_h(Extent::H48.px())
            .overflow_y_scroll()
            .child(heading)
            .children(rows)
            .thumbs();
        Some(mark("ade-automations", list).into_any_element())
    }

    fn run_row(&self, run: Run, cx: &mut Context<Self>) -> AnyElement {
        let id = run.id.clone();
        let expanded = self.expanded_run.as_deref() == Some(&run.id);
        let elapsed = elapsed_text(&run, Clock::now(cx).as_millisecond());
        let status = badge(SharedString::from(format!("ade-automation-status-{id}")))
            .variant(state_variant(&run.state))
            .label(t(cx, state_label(&run.state), &[]));
        let toggled = id.clone();
        let summary = div()
            .id(SharedString::from(format!("ade-automation-toggle-{id}")))
            .role(Role::Button)
            .aria_expanded(expanded)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_by(Space::S3)
            .cursor_pointer()
            .child(status)
            .children((run.kind == "smart").then(|| icon("sparkle").sized(IconSize::Xs)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(text(run.script_name.clone())),
            )
            .children((!run.branch_label.is_empty()).then(|| {
                div()
                    .flex_none()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(run.branch_label.clone()))
            }))
            .child(
                div()
                    .flex_none()
                    .ml_auto()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(elapsed)),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_run(&toggled, cx)));
        let mut line = div().flex().items_center().gap_by(Space::S3).child(summary);
        if run.kind == "smart" {
            let shown = run.clone();
            line = line.child(
                action_button("ade-automation-open")
                    .icon("go-to-file")
                    .label(t(cx, common::ACTION_OPEN_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(move |window, cx| open(&shown, window, cx)),
            );
        }
        if run.state == "running" {
            let stopped = id.clone();
            line = line.child(
                action_button("ade-automation-stop")
                    .icon("debug-stop")
                    .label(t(cx, common::ACTION_STOP_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(move |window, cx| {
                        let action = RunAction {
                            run_id: stopped.clone(),
                            verb: RunVerb::Stop,
                        };
                        Actions::run(action, window.window_handle(), cx);
                    }),
            );
        }
        // A button's testid is its element id, so each row needs its own parent id.
        let line = div()
            .id(SharedString::from(format!("ade-automation-line-{id}")))
            .child(line);
        let outcome = run.outcome.as_ref().filter(|_| expanded).map(|o| {
            let said = [&o.reason, &o.summary, &o.last_error]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(|s| div().child(text(s.clone())));
            div()
                .flex()
                .flex_col()
                .pt(Space::S2.px())
                .text_scale(TextSize::Sm)
                .children(said)
        });
        mark(
            "ade-automation-row",
            div().flex().flex_col().child(line).children(outcome),
        )
        .data("run-state", run.state)
        .into_any_element()
    }
}
