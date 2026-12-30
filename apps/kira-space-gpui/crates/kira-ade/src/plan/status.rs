//! A task's tag and status cell: the step, the chip of its most urgent wait and what each waits on.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_ade_state::board::needs::{NeedsItem, WaitKind, What};
use kira_ade_state::board::tags::Tone;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, inked_of};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::row;
use kira_ui::scale::{IconSize, Leading, Space, Width};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::FocusSessionArgs;
use kira_wire::bridge;

use super::PlanView;
use super::model::Card;
use super::row::tone_colour;
use crate::text::keyed;

/// Why a task stands where it does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskTag {
    Review,
    Untracked,
    Done,
}

/// The mark of a task that waits on something.
pub(crate) fn waiting_mark() -> impl IntoElement {
    mark(
        "ade-task-waiting-on",
        div().child(
            icon("watch")
                .sized(IconSize::Sm)
                .ink(colours::FG_MUTED.hsla()),
        ),
    )
}

impl TaskTag {
    pub(super) fn of(kind: &str, done: bool) -> Option<Self> {
        match kind {
            "review" => Some(Self::Review),
            "parked" => Some(Self::Untracked),
            _ => done.then_some(Self::Done),
        }
    }

    /// The tag's glyph; its label is the accessible name.
    pub(super) fn draw(self, card: &Card, cx: &App) -> AnyElement {
        let (kind, tone, glyph) = match self {
            Self::Review => ("review", Tone::Blue, "eye"),
            Self::Untracked => ("noTracking", Tone::Grey, "circle-slash"),
            Self::Done => ("done", Tone::Purple, "pass-filled"),
        };
        let label = match self {
            Self::Review => t(cx, common::REVIEW_LABEL, &[]),
            Self::Untracked => t(cx, space::ADE_BOARD_NO_TRACKING_LABEL, &[]),
            Self::Done => t(cx, common::DONE_STATUS, &[]),
        };
        let tip = match self {
            Self::Review => {
                let owner = if card.owner.is_empty() {
                    t(cx, space::ADE_TASK_PANEL_SOMEONE_LABEL, &[])
                } else {
                    card.owner.clone()
                };
                t(
                    cx,
                    space::ADE_TASK_PANEL_REVIEW_NOTE_BODY,
                    &[("owner", Arg::Text(owner))],
                )
            }
            Self::Untracked => t(cx, space::ADE_BOARD_TASK_PARKED_TOOLTIP, &[]),
            Self::Done => t(cx, space::ADE_BOARD_TASK_DONE_TOOLTIP, &[]),
        };
        let body = div()
            .id(SharedString::from(format!("ade-task-tag-{}", card.task_id)))
            .flex_none()
            .role(Role::Image)
            .aria_label(SharedString::from(label.clone()))
            .delayed_tooltip(tooltip_of(tooltip_card(label).hint(tip)))
            .child(
                icon(glyph)
                    .sized(IconSize::Sm)
                    .ink(tone_colour(tone).hsla()),
            );
        let tag = mark("ade-tag", body)
            .kind(kind)
            .tone(tone.name())
            .data("icon", glyph);
        inked_of(tone_colour(tone), tag).into_any_element()
    }
}

/// Where a status cell stands. The panel caps it at `max`; a shelf row does not say that a parked
/// task has no tracking.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum CellPlace {
    Card,
    Panel { max: Pixels },
    Shelf,
}

impl PlanView {
    /// The step, the chip of the most urgent wait, the untracked badge of a parked task and the
    /// waiting mark; the tip over them tells every wait. The step alone gives way to the width.
    pub(crate) fn status_cell(
        &self,
        card: &Card,
        place: CellPlace,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let chip = card.chip.map(|kind| self.chip(kind, card, cx));
        let parked = (chip.is_none() && card.parked && place != CellPlace::Shelf).then(|| {
            badge("ade-task-status")
                .attr("kind", "parked")
                .attr("tone", "")
                .label(t(cx, space::ADE_BOARD_NO_TRACKING_LABEL, &[]))
                .into_any_element()
        });
        let step = (!card.step.is_empty()).then(|| {
            // The web's `max-w-[20ch]`: cut with an ellipsis, never pushed under the chip.
            let step = div()
                .min_w_0()
                .max_chars(20, TextSize::Sm, cx)
                .truncate()
                .child(text(card.step.clone()));
            mark("ade-task-step", step)
        });
        let waiting = (!card.waiting_on.is_empty()).then(|| waiting_mark());
        let cell = row(Space::S2)
            .id(SharedString::from(format!("ade-status-{}", card.task_id)))
            .h(Leading::L18.px());
        // A card gives the cell its line's free room and the panel a share; a shelf row is as
        // wide as its words.
        let cell = match place {
            // Room for the widest chip and the waiting mark, whatever shares the line.
            CellPlace::Card => cell.flex_1().min_w(Width::W36.px()).overflow_hidden(),
            CellPlace::Panel { max } => cell.flex_none().max_w(max).overflow_hidden(),
            CellPlace::Shelf => cell.flex_none(),
        };
        let cell = cell
            .children(step)
            .children(chip.or(parked).map(|chip| div().flex_none().child(chip)))
            .children(waiting.map(|waiting| div().flex_none().child(waiting)));
        let has_tip =
            !card.step.is_empty() || !card.waits.is_empty() || !card.waiting_on.is_empty();
        let cell = cell.when(has_tip, |cell| {
            let mut tip = tooltip_card(card.step.clone()).titled();
            let agent = self.agent_args(cx);
            for wait in &card.waits {
                tip = tip.row(keyed(wait.kind.label_key(), cx), subject(wait, &agent, cx));
            }
            if !card.waiting_on.is_empty() {
                let what = [("what", Arg::Text(card.waiting_on.clone()))];
                tip = tip.hint(t(cx, space::ADE_WAITING_ON_WHAT_LABEL, &what));
            }
            cell.delayed_tooltip(tooltip_of(tip))
        });
        mark("ade-status-cell", cell)
    }

    /// A question chip opens the session that asks; every other chip only tells.
    fn chip(&self, kind: WaitKind, card: &Card, cx: &Context<Self>) -> AnyElement {
        let (testid, variant, tone) = ("ade-task-status", BadgeVariant::Warn, "warn");
        let label = keyed(kind.label_key(), cx);
        let ask = (kind == WaitKind::Question)
            .then(|| card.waits.iter().find(|w| w.kind == WaitKind::Question))
            .flatten();
        let Some(ask) = ask else {
            return badge(testid)
                .variant(variant)
                .attr("kind", kind.name())
                .attr("tone", tone)
                .label(label)
                .into_any_element();
        };
        let view = cx.entity();
        let (task_id, session_id) = (ask.task_id.clone(), ask.session_id.clone());
        action_button(testid)
            .focus_key(format!("ade-question-{task_id}"))
            .content(badge("ade-question-face").variant(variant).label(label))
            .name(what_text(ask, &self.agent_args(cx), cx))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Inline)
            .disabled(self.opening.pending())
            .data("kind", kind.name())
            .data("tone", tone)
            .on_press(move |_: &mut Window, cx| {
                // The card under the chip must not select.
                cx.stop_propagation();
                view.update(cx, |this, cx| {
                    this.focus_asking(task_id.clone(), session_id.clone(), cx);
                });
            })
            .into_any_element()
    }

    /// Raises the window that holds the session; with none, the task is selected here.
    fn focus_asking(&mut self, task_id: String, session_id: String, cx: &mut Context<Self>) {
        let args = FocusSessionArgs {
            session_id: session_id.clone(),
            task_id: task_id.clone(),
        };
        self.opening.run(
            cx,
            |this: &mut Self| &mut this.opening,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_FOCUS_SESSION, (args,), cx);
                async move { Ok(call.await.unwrap_or(false)) }
            },
            move |shown, this, cx| {
                if !shown {
                    this.panel.reveal_session(&task_id, &session_id);
                    this.selected = Some(task_id);
                    cx.notify();
                }
            },
        );
    }
}

/// The row value of a wait: the asking branch where it has one, else the sentence.
fn subject(wait: &NeedsItem, agent: &[(&str, Arg)], cx: &App) -> String {
    match &wait.what {
        What::Question { branch: Some(name) } => branch_name(name, cx),
        _ => what_text(wait, agent, cx),
    }
}

/// A branch as a wait names it: an empty name is a new branch.
fn branch_name(name: &str, cx: &App) -> String {
    if name.is_empty() {
        t(cx, common::NEW_BRANCH_LABEL, &[])
    } else {
        name.to_string()
    }
}

fn what_text(wait: &NeedsItem, agent: &[(&str, Arg)], cx: &App) -> String {
    let say = |message, args: &[(&str, Arg)]| t(cx, message, &[args, agent].concat());
    match &wait.what {
        What::Approval => say(space::ADE_NEEDS_WHAT_APPROVAL_LABEL, &[]),
        What::ReviewRequested => say(space::ADE_NEEDS_WHAT_REVIEW_REQUESTED_LABEL, &[]),
        What::Question { branch: None } => say(space::ADE_NEEDS_WHAT_QUESTION_SPEC_LABEL, &[]),
        What::Question { branch: Some(name) } => say(
            space::ADE_NEEDS_WHAT_QUESTION_LABEL,
            &[("branch", Arg::Text(branch_name(name, cx)))],
        ),
    }
}
