//! The review window's title bar: the task it belongs to and the branch under review.

use gpui::{App, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use kira_core::text::t;
use kira_core::view::task_bar::task_bar;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::badge;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_wire::adewire::ReviewWindowTarget;

use super::ReviewWindow;

/// The name of a task with no title of its own.
pub(super) fn untitled(cx: &App) -> SharedString {
    t(cx, space::ADE_BOARD_NEW_TASK_LABEL, &[]).into()
}

pub(super) fn header(
    window: &ReviewWindow,
    target: &ReviewWindowTarget,
    face: Option<(String, &'static str)>,
    cx: &App,
) -> impl IntoElement + use<> {
    let (title, hue) = match face {
        Some((title, hue)) => (title, Some(hue)),
        None => (target.branch.clone(), None),
    };
    let base = t(
        cx,
        space::ADE_REVIEW_HEADER_BASE_LABEL,
        &[("base", Arg::Text(target.base.clone()))],
    );
    task_bar(
        "ade-review-header",
        "ade-review-title",
        t(cx, common::REVIEW_LABEL, &[]),
        "git-compare",
        title,
    )
    .hue(hue)
    .meta(badge("ade-review-repo").child(text(window.repo_label(&target.code_repo_id, cx))))
    .meta(mark(
        "ade-review-branch",
        div()
            .min_w_0()
            .truncate()
            .text_scale(TextSize::Sm)
            .child(text(target.branch.clone())),
    ))
    .meta(mark(
        "ade-review-base",
        div()
            .flex_none()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(base)),
    ))
}
