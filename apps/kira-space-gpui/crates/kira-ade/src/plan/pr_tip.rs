//! The hover card of a pull request glyph: title, state and each part the host reports.

use kira_ui::column;
use kira_ui::controls::inked_medium;
use kira_ui::controls::{inked, muted};
use kira_ui::scale::{Space, Width};
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyView, App, ParentElement as _, Styled as _, Window, div};
use gpui_component::tooltip::Tooltip;
use kira_ade_state::board::tags::PrLook;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, git, space};
use kira_ui::tokens::{Colour, colours};
use kira_ui::{mark, text};
use kira_wire::adewire::ChangeRequest;

struct Line {
    part: &'static str,
    label: String,
    value: String,
    colour: Option<Colour>,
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
        state_colour: Colour,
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
        let (error, warn) = (colours::ERROR, colours::WARN);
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
                let value = div().min_w_0().flex_1().map(|el| match line.colour {
                    Some(colour) => el.child(inked(colour, line.value.clone())),
                    None => el.child(text(line.value.clone())),
                });
                kira_ui::row(Space::S5)
                    .items_start()
                    .child(muted(line.label.clone()).flex_none().wide(Width::W20))
                    .child(
                        mark("pr-glyph-part", value)
                            .role(gpui::Role::Definition, line.value.clone())
                            .data("part", line.part),
                    )
            });
            let title = mark(
                "tooltip-details-title",
                inked_medium(colours::FG, tip.title.clone()),
            );
            let body = column(Space::S1)
                .max_wide(Width::W90)
                .child(title)
                .children(rows);
            mark("tooltip", mark("pr-glyph-tip", body)).data("slot", "tooltip-content")
        })
        .build(window, cx)
    }
}
