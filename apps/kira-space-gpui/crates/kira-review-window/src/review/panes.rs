//! The three panes: files left, diffs centre, agent right. Stored widths are clamped to the row
//! (right first, then left, so the diffs keep their minimum) and never written back clamped.

use gpui::px;
use gpui::{
    AnyElement, AnyView, App, Axis, IntoElement, ParentElement as _, Styled as _, Window, div,
};
use gpui_component::v_flex;
use kira_core::log;
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_ui::Space;
use kira_ui::controls::empty_state;
use kira_ui::mark::mark;
use kira_ui::panel::{PANE_GAP, SplitPane, pane_frame, split_panes};
use kira_ui::scale::FILES_SHARE;
use kira_ui::scale::REVIEW_LEFT_MIN_W;
use kira_ui::scale::REVIEW_LEFT_W;
use kira_ui::scale::REVIEW_PANE_CHROME;
use kira_ui::scale::REVIEW_RIGHT_MIN_W;
use kira_ui::scale::REVIEW_RIGHT_W;
use kira_ui::scale::Width;
use kira_ui::tokens::colours;

const LEFT_KEY: &str = "kira.ade.review.leftWidth";
const RIGHT_KEY: &str = "kira.ade.review.rightWidth";

fn stored(key: &str, default: f32, cx: &App) -> f32 {
    Persisted::read::<f64>(key, cx).map_or(default, |width| width as f32)
}

fn keep(key: &str, width: f32, shown: f32, cx: &App) {
    if (width - shown).abs() < 1.0 {
        return;
    }
    if let Err(error) = Persisted::write(key, &(width.round() as i64), cx) {
        log::warn("adeReview", "cannot save a pane width", Some(&error));
    }
}

/// What the left pane stacks.
pub(super) struct Left {
    pub(super) files: AnyView,
    pub(super) banner: Option<AnyElement>,
    pub(super) below: AnyView,
}

pub(super) fn panes(
    left_parts: Left,
    strip: AnyView,
    agent: AnyView,
    centre: Option<AnyView>,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let row = f32::from(window.viewport_size().width);
    let centre_min = f32::from(Width::W80.px());
    let right_max =
        (row - REVIEW_LEFT_MIN_W - centre_min - REVIEW_PANE_CHROME).max(REVIEW_RIGHT_MIN_W);
    let right = stored(RIGHT_KEY, REVIEW_RIGHT_W, cx).clamp(REVIEW_RIGHT_MIN_W, right_max);
    let left_max = (row - centre_min - REVIEW_PANE_CHROME - right).max(REVIEW_LEFT_MIN_W);
    let left = stored(LEFT_KEY, REVIEW_LEFT_W, cx).clamp(REVIEW_LEFT_MIN_W, left_max);
    let resize = t(cx, space::ADE_PANEL_RESIZE_LABEL, &[]);

    let left_pane = mark(
        "ade-review-left",
        pane_frame(
            v_flex()
                .size_full()
                .children(left_parts.banner)
                .child(mark(
                    "ade-review-files",
                    v_flex().flex_1().min_h_0().child(left_parts.files),
                ))
                .child(
                    v_flex()
                        .flex_none()
                        .max_h(gpui::relative(FILES_SHARE))
                        .child(left_parts.below),
                ),
        ),
    );
    let body = match centre {
        Some(view) => view.into_any_element(),
        None => empty_state(t(cx, space::ADE_REVIEW_WINDOW_EMPTY_HINT_EMPTY_HINT, &[]))
            .icon("diff")
            .fill(true)
            .testid("ade-review-empty")
            .into_any_element(),
    };
    let centre_pane = mark(
        "ade-review-centre",
        pane_frame(
            v_flex()
                .size_full()
                .child(mark("ade-review-tabs", div().flex_none().child(strip)))
                .child(v_flex().flex_1().min_h_0().child(body)),
        ),
    );
    let right_pane = mark("ade-review-right", pane_frame(agent));
    let panes = vec![
        SplitPane::new(left_pane)
            .size(left)
            .range(REVIEW_LEFT_MIN_W, left_max)
            .fixed()
            .divider_label(resize.clone())
            .divider_testid("ade-panel-resize-handle"),
        SplitPane::new(centre_pane).min_size(centre_min),
        SplitPane::new(right_pane)
            .size(right)
            .range(REVIEW_RIGHT_MIN_W, right_max)
            .fixed()
            .divider_label(resize)
            .divider_testid("ade-panel-resize-handle"),
    ];
    let split = split_panes("ade-review-split", Axis::Horizontal, panes)
        .gutter(PANE_GAP)
        .on_resize(move |sizes, _, cx| {
            if let (Some(&new_left), Some(&new_right)) = (sizes.first(), sizes.get(2)) {
                keep(LEFT_KEY, new_left, left, cx);
                keep(RIGHT_KEY, new_right, right, cx);
            }
        });
    div()
        .flex_1()
        .min_h_0()
        .h(px(0.0))
        .px(px(PANE_GAP))
        .pb(Space::S1.px())
        .bg(colours::BG_CHROME.hsla())
        .child(split)
        .into_any_element()
}
