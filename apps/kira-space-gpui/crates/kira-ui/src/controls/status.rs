//! Status dot, progress bar and skeleton block.
//!
//! gpui-component's `Progress` and `Skeleton` take the theme's colours and have no `data-*`
//! values or the 4 px track of the web; they are drawn here from tokens.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, Styled as _, div, pulsating_between, px, relative,
};

use super::tone::{Tone, tint};
use crate::mark::{Mark, Widget, mark};
use crate::style::KiraStyle as _;
use crate::tokens::{colours, lengths};

const PULSE: Duration = Duration::from_millis(2000);

/// One 8 px status dot. `pulse` marks a transitional state; `label` names it for a spec.
pub fn status_dot(tone: Tone, pulse: bool, label: Option<SharedString>) -> Mark<AnyElement> {
    let dot = div()
        .flex_none()
        .size(px(lengths::S_4))
        .rounded_full()
        .bg(tone.colour().hsla());
    let drawn = if pulse {
        dot.with_animation(
            "status-pulse",
            Animation::new(PULSE)
                .repeat()
                .with_easing(pulsating_between(0.5, 1.0)),
            |dot, alpha| dot.opacity(alpha),
        )
        .into_any_element()
    } else {
        dot.into_any_element()
    };
    mark("status-dot", drawn)
        .tone(tone.name())
        .flag("pulse", pulse)
        .widget(Widget {
            role: label.is_some().then_some(Role::Image),
            label,
            ..Widget::default()
        })
}

/// A bar of `value` percent (0 to 100). The value is the mark's native `value`.
pub fn progress(value: f32) -> impl IntoElement {
    let value = value.clamp(0.0, 100.0);
    mark(
        "progress",
        div()
            .flex()
            .w_full()
            .h(px(lengths::S_2))
            .rounded_full()
            .overflow_hidden()
            .bg(tint(colours::CONTROL_EDGE, 0.5))
            .child(
                div()
                    .h_full()
                    .w(relative(value / 100.0))
                    .bg(colours::PROGRESS_FILL.hsla()),
            ),
    )
    .widget(Widget {
        role: Some(Role::ProgressIndicator),
        value: Some(format!("{value}").into()),
        ..Widget::default()
    })
}

/// A pulsing placeholder block of the field colour.
pub fn skeleton(width: gpui::Pixels, height: gpui::Pixels) -> impl IntoElement {
    mark(
        "skeleton",
        div()
            .id("skeleton")
            .w(width)
            .h(height)
            .radius_sm()
            .bg(colours::BG_INPUT.hsla())
            .with_animation(
                "skeleton-pulse",
                Animation::new(PULSE)
                    .repeat()
                    .with_easing(pulsating_between(0.5, 1.0)),
                |block, alpha| block.opacity(alpha),
            ),
    )
}
