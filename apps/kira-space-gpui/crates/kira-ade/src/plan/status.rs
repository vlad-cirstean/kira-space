//! A task's tag and status cell: the step, the status and the untracked badge.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use kira_ade_state::board::tags::Tone;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{badge, inked_of, medium_of, muted};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::row;
use kira_ui::scale::{IconSize, Leading, Space, Width};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::{icon, mark, text};

use super::PlanView;
use super::model::Card;
use super::row::tone_colour;

/// Why a task stands where it does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskTag {
    Review,
    Untracked,
    Done,
}

/// A task's status in plain words; the step gives way before it does.
pub(crate) fn status_text(status: &str, cx: &App) -> impl IntoElement + use<> {
    let words = div()
        .max_chars(20, TextSize::Sm, cx)
        .truncate()
        .child(text(status.to_string()));
    mark("ade-task-status-text", medium_of(words).flex_none())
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
    /// The step, the task's status and the untracked badge of a parked task; the tip over them
    /// tells the step and the whole status. The step alone gives way to the width.
    pub(crate) fn status_cell(
        &self,
        card: &Card,
        place: CellPlace,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let parked = (card.parked && place != CellPlace::Shelf).then(|| {
            badge("ade-task-status")
                .attr("kind", "parked")
                .attr("tone", "")
                .label(t(cx, space::ADE_BOARD_NO_TRACKING_LABEL, &[]))
                .into_any_element()
        });
        let step = (!card.step.is_empty()).then(|| {
            // The web's `max-w-[20ch]`: cut with an ellipsis, never pushed under the badge.
            let step = div()
                .min_w_0()
                .max_chars(20, TextSize::Sm, cx)
                .truncate()
                .child(text(card.step.clone()));
            mark("ade-task-step", step)
        });
        let status = (!card.status.is_empty()).then(|| status_text(&card.status, cx));
        let dot = (step.is_some() && status.is_some()).then(|| muted("·").flex_none());
        let cell = row(Space::S2)
            .id(SharedString::from(format!("ade-status-{}", card.task_id)))
            .h(Leading::L18.px());
        // A card gives the cell its line's free room and the panel a share; a shelf row is as
        // wide as its words.
        let cell = match place {
            // Room for the status and the badge, whatever shares the line.
            CellPlace::Card => cell.flex_1().min_w(Width::W36.px()).overflow_hidden(),
            CellPlace::Panel { max } => cell.flex_none().max_w(max).overflow_hidden(),
            CellPlace::Shelf => cell.flex_none(),
        };
        let cell = cell
            .children(step)
            .children(dot)
            .children(status)
            .children(parked.map(|badge| div().flex_none().child(badge)));
        let has_tip = !card.step.is_empty() || !card.status.is_empty();
        let cell = cell.when(has_tip, |cell| {
            let mut tip = tooltip_card(card.step.clone()).titled();
            if !card.status.is_empty() {
                let label = t(cx, common::FIELD_STATUS_LABEL, &[]);
                tip = tip.row(label, card.status.clone());
            }
            cell.delayed_tooltip(tooltip_of(tip))
        });
        mark("ade-status-cell", cell)
    }
}
