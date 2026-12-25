//! The row of a list that is no tree: leading glyph, title, meta and actions.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::controls::{Press, focus_for, muted_sm, pressable};
use crate::layout::row;
use crate::mark::{mark, text};
use crate::scale::{Height, Space};
use crate::style::{FocusRing as _, KiraStyle as _, Truncate};
use crate::tokens::colours;

#[derive(IntoElement)]
pub struct ItemRow {
    testid: SharedString,
    title: SharedString,
    note: Option<SharedString>,
    inset: Space,
    focus: Option<FocusHandle>,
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
        note: None,
        inset: Space::S4,
        focus: None,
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
    push_methods!(leading => leading, meta => meta, action => actions);
    press_methods!();

    /// Muted words that follow the title.
    #[must_use]
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The side padding, for a row that lines up with a tree's rows.
    #[must_use]
    pub fn inset(mut self, inset: Space) -> Self {
        self.inset = inset;
        self
    }

    /// A handle the caller holds, as a virtual list's rows do.
    #[must_use]
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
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
}

impl RenderOnce for ItemRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.focus_key.as_ref().unwrap_or(&self.testid);
        let focus = match self.focus {
            Some(focus) => focus,
            None => focus_for(key, window, cx),
        };
        let selected = self.selected;
        let title = div()
            .truncated(Truncate::End)
            .child(text(self.title.clone()));
        let title = match self.note {
            None => title.flex_1(),
            Some(note) => row(Space::S2)
                .items_stretch()
                .flex_1()
                .min_w_0()
                .child(title.min_w_0())
                .child(muted_sm(note)),
        };
        let line = pressable(key.clone(), &focus, false, self.on_press)
            .role(Role::ListBoxOption)
            .aria_label(self.title.clone())
            .aria_selected(selected)
            .flex()
            .items_center()
            .gap_by(Space::S3)
            .w_full()
            .pad_x(self.inset)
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
            .child(title)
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
        let mut marked = mark(self.testid, line)
            .focus(&focus)
            .selected(selected)
            .role(Role::ListBoxOption, self.title);
        for (name, value) in self.data {
            marked = marked.data(&name, value);
        }
        marked
    }
}
