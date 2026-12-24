//! The first lines of a tall block, with a link that shows the rest.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

use crate::mark::{mark, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::colours;

use super::{Press, focus_for, pressable};

type OnToggle = Box<dyn Fn(&mut Window, &mut App)>;

/// Content past `limit` pixels is cut while not `expanded`; the toggle shows only then.
#[derive(IntoElement)]
pub struct Clamped {
    testid: SharedString,
    key: SharedString,
    limit: f32,
    expanded: bool,
    labels: (SharedString, SharedString),
    content: AnyElement,
    on_toggle: OnToggle,
}

/// `labels` are Show more and Show less. The toggle is marked `testid`, the box `<testid>-box`;
/// `key` tells apart blocks that share one test id.
pub fn clamped(
    testid: impl Into<SharedString>,
    key: impl Into<SharedString>,
    limit: f32,
    expanded: bool,
    labels: (SharedString, SharedString),
    content: impl IntoElement,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> Clamped {
    Clamped {
        testid: testid.into(),
        key: key.into(),
        limit,
        expanded,
        labels,
        content: content.into_any_element(),
        on_toggle: Box::new(on_toggle),
    }
}

impl RenderOnce for Clamped {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::Name(self.key.clone());
        let tall = window.use_keyed_state(id, cx, |_, _| false);
        let scroll = window
            .use_keyed_state(
                ElementId::Name(format!("{}-scroll", self.key).into()),
                cx,
                |_, _| ScrollHandle::new(),
            )
            .read(cx)
            .clone();
        let overflows = *tall.read(cx);
        let cut = overflows && !self.expanded;
        let limit = self.limit;
        let measured = div()
            .flex()
            .flex_col()
            .on_children_prepainted(move |bounds, window, cx| {
                let height: f32 = bounds.iter().map(|b| f32::from(b.size.height)).sum();
                let now = height > limit + 1.;
                if now != *tall.read(cx) {
                    tall.update(cx, |tall, _| *tall = now);
                    window.refresh();
                }
            })
            .child(div().flex_shrink_0().child(self.content));
        let inner = div()
            .id("clamped-box")
            .track_scroll(&scroll)
            .w_full()
            .min_w_0()
            .when(cut, |el| el.max_h(px(limit)).overflow_hidden())
            .child(measured);
        let (more, less) = self.labels;
        let label = if self.expanded { less } else { more };
        let on_toggle = self.on_toggle;
        let focus = focus_for(&self.key, window, cx);
        let press: Press = Rc::new(move |window: &mut Window, cx: &mut App| on_toggle(window, cx));
        let toggle = overflows.then(|| {
            let link = pressable("clamped-toggle", &focus, false, Some(press))
                .role(Role::Button)
                .aria_expanded(self.expanded)
                .cursor_pointer()
                .text_scale(TextSize::Sm)
                .text_color(colours::INFO.hsla())
                .focus_visible(|style| style.border_1().border_color(colours::FOCUS.hsla()))
                .child(text(label));
            mark(self.testid.clone(), link).focus(&focus)
        });
        div()
            .id(ElementId::Name(self.key.clone()))
            .flex()
            .flex_col()
            .items_start()
            .gap_0p5()
            .min_w_0()
            .child(
                mark(format!("{}-box", self.testid), inner)
                    .data("slot", "clamped-content-box")
                    .scroll(&scroll)
                    .flag("clamped", cut),
            )
            .children(toggle)
    }
}
