//! The review window's title bar: the task it belongs to and the branch under review.

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use kira_core::text::short_sha;
use kira_core::text::t;
use kira_core::view::task_bar::task_bar;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_wire::adewire::ReviewWindowTarget;

use kira_ui::controls::{ButtonVariant, Tone, action_button};
use kira_ui::overlay::tooltip_card;
use kira_wire::gitrpc::ChangeRequestReviewStateResult;

use super::ReviewWindow;
use super::actions::Actions;
use super::submit::{head_stale, short};
use super::sync::{SyncStrip, hinted, hinted_pill};
use gpui::prelude::FluentBuilder as _;

/// The name of a task with no title of its own.
pub(super) fn untitled(cx: &App) -> SharedString {
    t(cx, space::ADE_BOARD_NEW_TASK_LABEL, &[]).into()
}

pub(super) fn header(
    window: &ReviewWindow,
    target: &ReviewWindowTarget,
    face: Option<(String, &'static str)>,
    dirty: usize,
    parts: Parts,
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
    .meta(base_label(target, base, &parts.sync, cx))
    .meta(parts.sync)
    .when(dirty > 0, |bar| bar.meta(uncommitted(dirty, cx)))
    .when_some(parts.head, |bar, head| bar.meta(head))
    .action(parts.actions)
}

fn base_label(
    target: &ReviewWindowTarget,
    label: String,
    sync: &Entity<SyncStrip>,
    cx: &App,
) -> AnyElement {
    let shown = mark(
        "ade-review-base",
        div()
            .flex_none()
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_MUTED.hsla())
            .child(text(label)),
    );
    if !sync.read(cx).remote_base(cx) {
        return shown.into_any_element();
    }
    let hint = t(
        cx,
        space::ADE_REVIEW_SYNC_REMOTE_BASE_HINT,
        &[("base", Arg::Text(target.base.clone()))],
    );
    hinted_pill("ade-review-base", shown, hint).into_any_element()
}

fn uncommitted(count: usize, cx: &App) -> impl IntoElement + use<> {
    let count = [("count", Arg::Count(count as i64))];
    hinted(
        "ade-review-uncommitted",
        BadgeVariant::Warn,
        t(cx, space::ADE_REVIEW_HEADER_UNCOMMITTED_LABEL, &count),
        t(cx, space::ADE_REVIEW_HEADER_UNCOMMITTED_HINT, &count),
    )
}

/// The header's parts that live in views of their own.
pub(super) struct Parts {
    pub(super) sync: Entity<SyncStrip>,
    pub(super) actions: Entity<Actions>,
    pub(super) head: Option<AnyElement>,
}

/// Whether the local branch is at the change request's head; nothing without an open request and
/// a local branch.
pub(super) fn head_pill(
    state: Option<&ChangeRequestReviewStateResult>,
    cx: &App,
) -> Option<AnyElement> {
    let state =
        state.filter(|s| s.kind == "ok" && s.state == "open" && !s.local_head_sha.is_empty())?;
    let stale = head_stale(state);
    let params = [("short", Arg::Text(short(Some(state), cx)))];
    let button =
        action_button("ade-review-head").data("head", if stale { "stale" } else { "current" });
    let button = if stale {
        let shas = format!(
            "{} \u{2192} {}",
            short_sha(&state.local_head_sha),
            short_sha(&state.head_sha)
        );
        button
            .variant(ButtonVariant::Toolbar)
            .tone(Tone::Warn)
            .label(t(cx, common::STALE_STATUS, &[]))
            .tooltip(
                tooltip_card(t(cx, space::ADE_REVIEW_ACTIONS_HEAD_DIFFERS_HINT, &params))
                    .details(shas),
            )
    } else {
        let hint = t(cx, space::ADE_REVIEW_HEADER_HEAD_CURRENT_HINT, &params);
        button
            .variant(ButtonVariant::Title)
            .icon("check")
            .label(t(cx, space::ADE_REVIEW_HEADER_HEAD_CURRENT_LABEL, &params))
            .tooltip(tooltip_card(hint).details(short_sha(&state.head_sha).to_owned()))
    };
    Some(button.into_any_element())
}
