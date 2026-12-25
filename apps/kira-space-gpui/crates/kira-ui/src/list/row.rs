//! The row of a list that is no tree: leading glyph, title, meta and actions.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::controls::{Press, focus_for, pressable};
use crate::layout::row;
use crate::mark::{mark, text};
use crate::scale::{Height, Space};
use crate::style::{FocusRing as _, KiraStyle as _, Truncate};
use crate::tokens::colours;

#[derive(IntoElement)]
pub struct ItemRow {
    testid: SharedString,
    title: SharedString,
    leading: Vec<AnyElement>,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    selected: bool,
    fill: bool,
    on_press: Option<Press>,
    focus_key: Option<SharedString>,
    data: Vec<(SharedString, SharedString)>,
}

/// One row of a list, one row height high.
pub fn list_row(testid: impl Into<SharedString>, title: impl Into<SharedString>) -> ItemRow {
    ItemRow {
        testid: testid.into(),
        title: title.into(),
        leading: Vec::new(),
        meta: Vec::new(),
        actions: Vec::new(),
        selected: false,
        fill: false,
        on_press: None,
        focus_key: None,
        data: Vec::new(),
    }
}

impl ItemRow {
    #[must_use]
    pub fn leading(mut self, item: impl IntoElement) -> Self {
        self.leading.push(item.into_any_element());
        self
    }

    #[must_use]
    pub fn meta(mut self, item: impl IntoElement) -> Self {
        self.meta.push(item.into_any_element());
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Takes the box a virtual list gives it, in place of one row height.
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    #[must_use]
    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(std::rc::Rc::new(press));
        self
    }

    /// Keys the focus handle by `key` instead of the test id, for rows that repeat a test id.
    #[must_use]
    pub fn focus_key(mut self, key: impl Into<SharedString>) -> Self {
        self.focus_key = Some(key.into());
        self
    }

    /// A `data-*` value a spec reads.
    #[must_use]
    pub fn data(mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.data.push((name.into(), value.into()));
        self
    }
}

impl RenderOnce for ItemRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.focus_key.as_ref().unwrap_or(&self.testid);
        let focus = focus_for(key, window, cx);
        let selected = self.selected;
        let line = pressable(key.clone(), &focus, false, self.on_press)
            .role(Role::ListBoxOption)
            .aria_label(self.title.clone())
            .aria_selected(selected)
            .flex()
            .items_center()
            .gap_by(Space::S3)
            .w_full()
            .pad_x(Space::S4)
            .focus_ring()
            .map(|el| {
                if self.fill {
                    el.h_full()
                } else {
                    el.tall(Height::Row)
                }
            })
            .map(|el| {
                if selected {
                    el.bg(colours::SELECT.hsla())
                } else {
                    el.hover(|el| el.bg(colours::BG_INPUT.hsla()))
                }
            })
            .children(self.leading)
            .child(
                div()
                    .flex_1()
                    .truncated(Truncate::End)
                    .child(text(self.title)),
            )
            .when(!self.meta.is_empty(), |el| {
                el.child(
                    row(Space::S3)
                        .flex_none()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .children(self.meta),
                )
            })
            .when(!self.actions.is_empty(), |el| {
                el.child(row(Space::S2).flex_none().children(self.actions))
            });
        let mut marked = mark(self.testid, line).focus(&focus).selected(selected);
        for (name, value) in self.data {
            marked = marked.data(&name, value);
        }
        marked
    }
}
