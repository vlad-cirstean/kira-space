//! The hover card of a pull request glyph: title, state and each part the host reports.

use kira_ui::scale::{Space, Width};
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyView, App, Hsla, ParentElement as _, Styled as _, Window, div};
use gpui_component::tooltip::Tooltip;
use kira_ade_state::board::tags::PrLook;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, git, space};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::ChangeRequest;

struct Line {
    part: &'static str,
    label: String,
    value: String,
    colour: Option<Hsla>,
}

#[derive(Default)]
pub(super) struct PrTip {
    title: String,
    lines: Vec<Line>,
}

impl PrTip {
    /// `state_colour` tints the state of a request that is over.
    pub(super) fn new(
        request: &ChangeRequest,
        look: &PrLook,
        state_colour: Hsla,
        cx: &App,
    ) -> Rc<Self> {
        let word = |message| t(cx, message, &[]);
        let line = |part, label: String, value: String, colour| Line {
            part,
            label,
            value,
            colour,
        };
        let state = match request.state.as_str() {
            "open" => word(common::ACTION_OPEN_LABEL),
            "draft" => word(common::DRAFT_STATUS),
            "merged" => word(common::MERGED_STATUS),
            "closed" => word(space::COMMON_CHANGE_REQUEST_CLOSED_UNMERGED_STATUS),
            other => other.to_string(),
        };
        let over = matches!(request.state.as_str(), "closed" | "merged");
        let mut lines = vec![line(
            "state",
            word(git::CHANGE_REQUEST_STATE_LABEL),
            state,
            over.then_some(state_colour),
        )];
        if !request.base_ref.is_empty() {
            lines.push(line(
                "base",
                word(space::ADE_PR_ROW_INTO_LABEL),
                request.base_ref.clone(),
                None,
            ));
        }
        let (error, warn) = (colours::ERROR.hsla(), colours::WARN.hsla());
        if let Some((checks, _)) = &look.checks {
            let (value, colour) = match checks.as_str() {
                "success" => (space::COMMON_CHANGE_REQUEST_CHECK_PASSED_STATUS, None),
                "failure" => (common::STATE_FAILED_STATUS, Some(error)),
                "error" => (
                    space::COMMON_CHANGE_REQUEST_CHECK_ERRORED_STATUS,
                    Some(error),
                ),
                _ => (common::STATE_PENDING_STATUS, Some(warn)),
            };
            let label = word(space::ADE_PR_ROW_CHECKS_LABEL);
            lines.push(line("checks", label, word(value), colour));
        }
        if let Some(review) = look.review {
            let (value, colour) = match review {
                "approved" => (space::COMMON_CHANGE_REQUEST_REVIEW_APPROVED_STATUS, None),
                "changesRequested" => (
                    space::COMMON_CHANGE_REQUEST_REVIEW_CHANGES_REQUESTED_STATUS,
                    Some(warn),
                ),
                _ => (space::COMMON_CHANGE_REQUEST_REVIEW_REQUIRED_STATUS, None),
            };
            let label = word(common::REVIEW_LABEL);
            lines.push(line("review", label, word(value), colour));
        }
        if let Some(mergeable) = look.mergeable {
            let (value, colour) = if mergeable == "conflicting" {
                let value = space::COMMON_CHANGE_REQUEST_MERGEABLE_CONFLICTING_STATUS;
                (value, Some(error))
            } else {
                (space::COMMON_CHANGE_REQUEST_MERGEABLE_CLEAN_STATUS, None)
            };
            let label = word(common::MERGE_LABEL);
            lines.push(line("mergeable", label, word(value), colour));
        }
        if look.auto_merge {
            let label = word(space::ADE_PR_ROW_AUTO_MERGE_LABEL);
            lines.push(line("autoMerge", label, word(common::ON_STATUS), None));
        }
        for (part, total, label) in [
            ("comments", look.comments, git::REVIEW_PANE_COMMENTS_LABEL),
            ("reviews", look.reviews, space::ADE_PR_ROW_REVIEWS_LABEL),
        ] {
            if let Some(total) = total {
                lines.push(line(part, word(label), total.to_string(), None));
            }
        }
        Rc::new(Self {
            title: request.title.clone(),
            lines,
        })
    }
}

/// The builder for `tooltip(..)` of the glyph.
pub(super) fn builder(tip: &Rc<PrTip>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let tip = tip.clone();
    move |window, cx| {
        let tip = tip.clone();
        Tooltip::element(move |_, _| {
            let rows = tip.lines.iter().map(|line| {
                let value = div()
                    .min_w_0()
                    .flex_1()
                    .when_some(line.colour, |el, colour| el.text_color(colour))
                    .child(text(line.value.clone()));
                div()
                    .flex()
                    .gap_by(Space::S5)
                    .child(
                        div()
                            .flex_none()
                            .wide(Width::W20)
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(line.label.clone())),
                    )
                    .child(
                        mark("pr-glyph-part", value)
                            .role(gpui::Role::Definition, line.value.clone())
                            .data("part", line.part),
                    )
            });
            let title = mark(
                "tooltip-details-title",
                div().medium().child(text(tip.title.clone())),
            );
            let body = div()
                .flex()
                .flex_col()
                .gap_by(Space::S1)
                .max_wide(Width::W90)
                .child(title)
                .children(rows);
            mark("tooltip", mark("pr-glyph-tip", body)).data("slot", "tooltip-content")
        })
        .build(window, cx)
    }
}
