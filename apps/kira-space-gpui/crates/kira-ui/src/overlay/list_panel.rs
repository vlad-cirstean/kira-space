//! A list of suggestions or results under its field: a `float` that takes no focus, so the field
//! keeps typing, and closes on a press outside both of them.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, IntoElement, Pixels, Point, RenderOnce, SharedString, Window,
    px,
};

use crate::overlay::Callback;
use crate::overlay::float::{Order, Place, float};
use crate::tokens::lengths;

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
