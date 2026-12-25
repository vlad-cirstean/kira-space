//! The radio row of record colours.

use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::scale::SWATCH;
use kira_ui::scale::SWATCH_RING_INSET;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use kira_ui::controls::colour_dot;
use kira_ui::mark;
use kira_ui::overlay::tooltip;
use kira_ui::tokens::{colours, lengths};

use super::hue;
use crate::text::t;

pub fn swatch_row(
    testid: &str,
    chosen: &str,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let chosen = if chosen.is_empty() { "none" } else { chosen };
    let pick = Rc::new(pick);
    let dots = hue::CHOICES.map(|name| {
        let checked = chosen == name;
        let label = t(cx, hue::label(name), &[]);
        let pick = pick.clone();
        let ring = checked.then(|| {
            div()
                .absolute()
                .inset(px(SWATCH_RING_INSET))
                .rounded_full()
                .border_2()
                .border_color(colours::FG.hsla())
        });
        let fill = hue::dot(name);
        let face = colour_dot(SWATCH, fill)
            .relative()
            .when(fill.is_some(), |el| {
                el.border_1().border_color(colours::BORDER.hsla())
            })
            .children(ring)
            .id(name)
            .role(Role::RadioButton)
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .aria_label(label.clone())
            .tab_index(0)
            .delayed_tooltip(tooltip(label, None))
            .on_click(move |_, window, cx| pick(name, window, cx));
        mark(format!("color-{name}"), face)
    });
    mark(
        testid.to_owned(),
        div()
            .flex()
            .flex_wrap()
            .gap(px(lengths::S_2))
            .children(dots),
    )
    .into_any_element()
}
