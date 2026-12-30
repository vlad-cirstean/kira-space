//! The radio row of record colours.

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div, px};
use kira_ui::controls::swatch;
use kira_ui::mark;
use kira_ui::tokens::lengths;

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
        let label = t(cx, hue::label(name), &[]);
        let pick = pick.clone();
        let face = swatch(
            format!("{testid}-{name}"),
            hue::dot(name),
            chosen == name,
            label,
            move |window, cx| {
                pick(name, window, cx);
            },
        );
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
