//! The three panes: files left, diffs centre, agent right. Stored widths are clamped to the row
//! (right first, then left, so the diffs keep their minimum) and never written back clamped.

use gpui::{
    AnyElement, AnyView, App, Axis, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};
use kira_core::log;
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::empty_state;
use kira_ui::mark::mark;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::tokens::colours;

const LEFT_MIN: f32 = 180.0;
const RIGHT_MIN: f32 = 280.0;
const CENTRE_MIN: f32 = 320.0;
/// What the two dividers take of the row.
const CHROME: f32 = 2.0;

const LEFT_KEY: &str = "kira.ade.review.leftWidth";
const RIGHT_KEY: &str = "kira.ade.review.rightWidth";
const LEFT_DEFAULT: f32 = 260.0;
const RIGHT_DEFAULT: f32 = 380.0;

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
    let right_max = (row - LEFT_MIN - CENTRE_MIN - CHROME).max(RIGHT_MIN);
    let right = stored(RIGHT_KEY, RIGHT_DEFAULT, cx).clamp(RIGHT_MIN, right_max);
    let left_max = (row - CENTRE_MIN - CHROME - right).max(LEFT_MIN);
    let left = stored(LEFT_KEY, LEFT_DEFAULT, cx).clamp(LEFT_MIN, left_max);
    let resize = t(cx, space::ADE_PANEL_RESIZE_LABEL, &[]);

    let frame = || {
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .border_1()
            .border_color(colours::BORDER.hsla())
    };
    let left_pane = mark(
        "ade-review-left",
        frame()
            .children(left_parts.banner)
            .child(mark(
                "ade-review-files",
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(left_parts.files),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .max_h(gpui::relative(0.4))
                    .child(left_parts.below),
            ),
    );
    let body = match centre {
        Some(view) => view.into_any_element(),
        None => mark(
            "ade-review-empty",
            div().size_full().child(
                empty_state(t(cx, space::ADE_REVIEW_WINDOW_EMPTY_HINT_EMPTY_HINT, &[]))
                    .icon("diff")
                    .fill(true),
            ),
        )
        .into_any_element(),
    };
    let centre_pane = mark(
        "ade-review-centre",
        frame()
            .child(mark("ade-review-tabs", div().flex_none().child(strip)))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body)),
    );
    let right_pane = mark("ade-review-right", frame().child(agent));
    let panes = vec![
        SplitPane::new(left_pane)
            .size(left)
            .range(LEFT_MIN, left_max)
            .fixed()
            .divider_label(resize.clone())
            .divider_testid("ade-panel-resize-handle"),
        SplitPane::new(centre_pane).min_size(CENTRE_MIN),
        SplitPane::new(right_pane)
            .size(right)
            .range(RIGHT_MIN, right_max)
            .fixed()
            .divider_label(resize)
            .divider_testid("ade-panel-resize-handle"),
    ];
    let split =
        split_panes("ade-review-split", Axis::Horizontal, panes).on_resize(move |sizes, _, cx| {
            if let (Some(&new_left), Some(&new_right)) = (sizes.first(), sizes.get(2)) {
                keep(LEFT_KEY, new_left, left, cx);
                keep(RIGHT_KEY, new_right, right, cx);
            }
        });
    div()
        .flex_1()
        .min_h_0()
        .h(px(0.0))
        .child(split)
        .into_any_element()
}
