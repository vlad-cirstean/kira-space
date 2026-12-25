//! The step rail of a task's timeline, at the top of the Main tab: a vertical stepper whose
//! substeps draw as tiles.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, div, px,
};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, badge, progress};
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::scale::{IconSize, Radius, STEP_MARK, SUB_STEP_MARK, Space, Width};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{TaskArgs, TaskTimeline, TimelineStep};
use kira_wire::bridge;

use crate::plan::{PlanView, watched};
use crate::text::keyed;

/// The read behind the rail, with the task it is for.
#[derive(Default)]
pub(super) struct Rail(Option<(String, Read)>);

type Read = Option<(Query<TaskTimeline>, Subscription)>;

struct Face {
    /// The bracket mark of the step list text.
    text: &'static str,
    glyph: &'static str,
    colour: Colour,
    label: &'static str,
    dim: bool,
}

fn face(mark: &str) -> Face {
    let (text, glyph, colour, label, dim) = match mark {
        "current" => (
            "[>]",
            "arrow-right",
            colours::INFO,
            "common.picker.current.label",
            false,
        ),
        "done" => ("[x]", "check", colours::OK, "common.done.status", false),
        "partial" => (
            "[~]",
            "pie-chart",
            colours::WARN,
            "space.ade.timeline.mark.partial.status",
            false,
        ),
        "failed" => (
            "[!]",
            "error",
            colours::ERROR,
            "common.state.failed.status",
            false,
        ),
        "skipped" => (
            "[-]",
            "circle-slash",
            colours::FG_MUTED,
            "common.skipped.status",
            true,
        ),
        "added" => ("[+]", "add", colours::INFO, "common.added.status", false),
        _ => (
            "[ ]",
            "circle-outline",
            colours::FG_MUTED,
            "common.state.pending.status",
            true,
        ),
    };
    Face {
        text,
        glyph,
        colour,
        label,
        dim,
    }
}

/// Where a step sits: what every row of one list shares.
struct Level<'a> {
    depth: usize,
    path: &'a str,
    playbook_found: bool,
}

impl PlanView {
    pub(crate) fn ensure_rail(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let rail = &self.panel.activity.rail.0;
        if rail.as_ref().is_some_and(|(task, _)| task == task_id) {
            return;
        }
        let args = TaskArgs {
            task_id: task_id.to_string(),
        };
        let query = watched!(bridge::ADE_TASK_SERVICE_TIMELINE, &(args,), cx);
        self.panel.activity.rail.0 = Some((task_id.to_string(), query));
    }

    /// Nothing while the task has no steps and waits on no one.
    pub(crate) fn step_rail(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, query) = self.panel.activity.rail.0.as_ref()?;
        let data = query.as_ref()?.0.state(cx).data?.clone();
        if data.steps.is_empty() && !data.needs_you {
            return None;
        }
        let mut head = div().flex().items_center().gap_by(Space::S4).child(
            div()
                .flex_1()
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(t(cx, space::ADE_TIMELINE_STEPS_LABEL, &[]))),
        );
        if data.total > 0 {
            let args = [
                ("closed", Arg::Count(data.closed)),
                ("total", Arg::Count(data.total)),
            ];
            let words = t(cx, space::ADE_TIMELINE_TOTAL_LABEL, &args);
            let done = data.closed as f32 / data.total as f32 * 100.;
            head = head
                .child(mark("ade-step-rail-total", div().child(text(words))))
                .child(div().wide(Width::W24).child(progress(done)));
        }
        if data.needs_you {
            let words = t(cx, common::NEEDS_YOU_STATUS, &[]);
            let chip = badge("ade-needs-you-badge")
                .variant(BadgeVariant::Warn)
                .label(words);
            head = head.child(mark("ade-needs-you", div().child(chip)));
        }
        let top = Level {
            depth: 0,
            path: "",
            playbook_found: data.playbook_found,
        };
        let rows = self.steps(&data.steps, &top, cx);
        let list = mark("ade-step-rail", div().flex().flex_col().children(rows));
        Some(
            mark(
                "ade-task-steps",
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap_by(Space::S2)
                    .child(head)
                    .child(list),
            )
            .into_any_element(),
        )
    }

    fn steps(
        &self,
        steps: &[TimelineStep],
        level: &Level<'_>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        steps
            .iter()
            .enumerate()
            .map(|(at, step)| self.step(steps, at, step, level, cx))
            .collect()
    }

    fn step(
        &self,
        all: &[TimelineStep],
        at: usize,
        step: &TimelineStep,
        level: &Level<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let face = face(&step.mark);
        let current = step.mark == "current";
        let n = at + 1;
        let path = if level.path.is_empty() {
            n.to_string()
        } else {
            format!("{}.{n}", level.path)
        };
        let off = level.playbook_found && step.off_playbook;
        let name_colour = if current {
            colours::INFO
        } else if face.dim {
            colours::FG_MUTED
        } else {
            colours::FG
        };
        let state = mark(
            "ade-step-rail-state",
            div()
                .size(px(0.))
                .overflow_hidden()
                .child(text(keyed(face.label, cx))),
        );
        let marker = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(if level.depth == 0 {
                STEP_MARK
            } else {
                SUB_STEP_MARK
            }))
            .rounded_full()
            .framed()
            .border_color(face.colour.hsla())
            .text_color(face.colour.hsla())
            .children((step.mark != "pending").then(|| icon(face.glyph).sized(IconSize::Xs)))
            .child(state);
        let name = mark(
            "ade-step-rail-name",
            div()
                .text_color(name_colour.hsla())
                .child(text(step.name.clone())),
        );
        let mut line =
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .min_w_0()
                .gap_x(Space::S3.px())
                .child(div().text_color(colours::FG_MUTED.hsla()).child(text(
                    if level.depth == 0 {
                        n.to_string()
                    } else {
                        path.clone()
                    },
                )))
                .child(name);
        if off {
            let chip = badge(SharedString::from(format!("ade-step-off-{path}")))
                .variant(BadgeVariant::Warn)
                .label(t(cx, space::ADE_TIMELINE_OFF_PLAYBOOK_LABEL, &[]));
            line = line.child(mark("ade-step-rail-off-playbook", div().child(chip)));
        }
        if !step.divergence.is_empty() {
            let words = t(cx, space::ADE_TIMELINE_DIVERGENCE_ACCEPTED_LABEL, &[]);
            let chip = badge(SharedString::from(format!("ade-step-diverged-{path}"))).label(words);
            let hover = div()
                .id(SharedString::from(format!("ade-step-divergence-{path}")))
                .child(chip)
                .tooltip(tooltip(step.divergence.clone(), None));
            line = line.child(mark("ade-step-rail-divergence", hover));
        }
        let progressed =
            (!step.steps.is_empty()).then(|| format!("{}/{}", step.closed, step.steps.len()));
        if let Some(progressed) = progressed.clone().filter(|_| level.depth == 0) {
            line = line.child(mark(
                "ade-step-rail-progress",
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(progressed)),
            ));
        }
        if step.repeats > 1 {
            let count = [("count", Arg::Count(step.repeats))];
            let words = t(cx, space::ADE_TIMELINE_REPEATS_LABEL, &count);
            line = line
                .child(badge(SharedString::from(format!("ade-step-repeats-{path}"))).label(words));
        }
        if !step.on_fail.is_empty() {
            let back = all.iter().position(|o| o.name == step.on_fail);
            let target = match back {
                Some(at) => format!("{} {}", at + 1, step.on_fail),
                None => step.on_fail.clone(),
            };
            let args = [("step", Arg::Text(target))];
            let words = t(cx, space::ADE_TIMELINE_ON_FAIL_LABEL, &args);
            line = line.child(mark(
                "ade-step-rail-on-fail",
                div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S2)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(icon("reply").sized(IconSize::Xs))
                    .child(text(words)),
            ));
        }
        let note = match (current, step.reason.is_empty()) {
            (false, false) => &step.reason,
            _ => &step.goal,
        };
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_1()
            .gap_by(Space::S1)
            .child(line);
        if !note.is_empty() {
            body = body.child(
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(note.clone())),
            );
        }
        if !step.steps.is_empty() {
            let below = Level {
                depth: level.depth + 1,
                path: &path,
                playbook_found: level.playbook_found,
            };
            let rows = self.steps(&step.steps, &below, cx);
            body = body.child(mark(
                "ade-step-rail-sub",
                div()
                    .flex()
                    .flex_col()
                    .gap_by(Space::S2)
                    .pt(Space::S2.px())
                    .children(rows),
            ));
        }
        let mut row = div()
            .flex()
            .items_start()
            .gap_by(Space::S4)
            .pad_y(Space::S2)
            .pad_x(Space::S3);
        if level.depth > 0 {
            row = row
                .framed()
                .round(Radius::Sm)
                .border_color(if step.mark == "failed" {
                    colours::ERROR.hsla()
                } else {
                    colours::BORDER.hsla()
                });
        } else if current {
            row = row.radius().bg(colours::BG_INPUT.hsla());
        }
        let mut marked = mark("ade-step-rail-item", row.child(marker).child(body))
            .data("depth", level.depth.to_string())
            .data("path", path)
            .data("mark", face.text)
            .data("n", n.to_string())
            .data("repeats", step.repeats.to_string())
            .data("on-fail", step.on_fail.clone())
            .data("reason", step.reason.clone())
            .data("progress", progressed.unwrap_or_default());
        if off {
            marked = marked.data("off-playbook", "true");
        }
        if !step.divergence.is_empty() {
            marked = marked.data("divergence", step.divergence.clone());
        }
        if current {
            marked = marked.data("current", "step");
        }
        marked.into_any_element()
    }
}
