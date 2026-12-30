//! A list of suggestions or results under its field: a `float` that takes no focus, so the field
//! keeps typing, and closes on a press outside both of them.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Anchor, AnyElement, App, Bounds, Div, ElementId, InteractiveElement as _, IntoElement, Pixels,
    Point, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

use crate::controls::{DISABLED_ALPHA, Press, pointer_press};
use crate::overlay::Callback;
use crate::overlay::float::{Order, Place, float};
use crate::tokens::{colours, lengths};

/// How one row of a popup list stands.
#[derive(Clone, Copy, Debug, Default)]
pub struct OptionState {
    /// The row the keys are on.
    pub active: bool,
    /// The chosen one.
    pub checked: bool,
    pub disabled: bool,
}

/// One row of any popup list: the fill of the keyboard row and of the chosen one, the fade of a
/// disabled one, and the pointer press. It takes no hover fill: a list moves `active` to the row
/// under the pointer. A list whose text box keeps the focus passes its rows no focus handle. The
/// caller lays out its cells and may give it another role.
pub fn option_row(
    id: impl Into<ElementId>,
    state: OptionState,
    on_pick: Option<Press>,
) -> Stateful<Div> {
    let row = div()
        .id(id.into())
        .flex()
        .items_center()
        .role(Role::ListBoxOption)
        .aria_selected(state.active && !state.disabled)
        .map(|el| match state {
            OptionState { disabled: true, .. } => el.opacity(DISABLED_ALPHA),
            OptionState { active: true, .. } => el.bg(colours::BG_INPUT.hsla()),
            OptionState { checked: true, .. } => el.bg(colours::SELECT.hsla()),
            _ => el,
        });
    match on_pick.filter(|_| !state.disabled) {
        Some(pick) => pointer_press(row, move |_, window, cx| pick(window, cx)),
        None => row,
    }
}

#[derive(IntoElement)]
pub struct ListPanel {
    content: AnyElement,
    place: Place,
    keeps: Vec<Rc<Cell<Bounds<Pixels>>>>,
    on_close: Option<Callback>,
    inline: bool,
}

/// `content` brings its own surface and must `occlude`. It hangs under the `relative` box the
/// panel is a child of, unless `at` places it.
pub fn list_panel(content: impl IntoElement) -> ListPanel {
    ListPanel {
        content: content.into_any_element(),
        place: Place::Under { inset: px(0.0) },
        keeps: Vec::new(),
        on_close: None,
        inline: false,
    }
}

impl ListPanel {
    #[must_use]
    pub fn under(mut self, inset: Pixels) -> Self {
        self.place = Place::Under { inset };
        self
    }

    /// Its top left corner at a point of the window, kept inside it.
    #[must_use]
    pub fn at(mut self, point: Point<Pixels>) -> Self {
        self.place = Place::At {
            point,
            corner: Anchor::TopLeft,
            gap: px(0.0),
            margin: Some(px(lengths::S_1)),
        };
        self
    }

    /// The live box of the field: a press in it is not outside the list.
    #[must_use]
    pub fn keep(mut self, field: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.keeps.push(field);
        self
    }

    /// Draws the content where it stands: the gallery.
    #[must_use]
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// Escape in the list and an outside press; the host draws it no more.
    #[must_use]
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ListPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = SharedString::new_static("list-panel");
        let mut floating = float(id, Order::List, self.place)
            .closes(self.on_close)
            .inline(self.inline)
            .child(self.content);
        floating.outside.keeps = self.keeps;
        floating.takes_focus = false;
        floating
    }
}
