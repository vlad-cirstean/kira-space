//! The radio row of record colours.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, px,
};
use kira_ui::mark;
use kira_ui::tokens::colours;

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
        mark(
            format!("color-{name}"),
            div()
                .id(name)
                .role(Role::RadioButton)
                .aria_toggled(if checked {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .aria_label(label)
                .tab_index(0)
                .size(px(18.0))
                .rounded_full()
                .border_2()
                .border_color(if checked {
                    colours::FG.hsla()
                } else {
                    colours::BORDER.hsla()
                })
                .when_some(hue::hue(name), |el, colour| el.bg(colour.hsla()))
                .on_click(move |_, window, cx| pick(name, window, cx)),
        )
    });
    mark(
        testid.to_owned(),
        div().flex().flex_wrap().gap(px(6.0)).children(dots),
    )
    .into_any_element()
}
