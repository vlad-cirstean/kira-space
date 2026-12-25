//! A box, bordered unless bare, around a list, as tall as its rows up to a limit.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    RenderOnce, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::VirtualList;
use crate::scale::{HAIRLINE, Height, Space};
use crate::tokens::colours;
use crate::{ScrollThumbs as _, ThumbsOf as _};

#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    max: Height,
    rows: Vec<AnyElement>,
    virtual_rows: Option<(VirtualList, Pixels)>,
    scroll: Option<ScrollHandle>,
    bare: bool,
}

/// Its children are plain rows and scroll past `max`.
pub fn list_box(id: impl Into<ElementId>, max: Height) -> ListBox {
    ListBox {
        id: id.into(),
        max,
        rows: Vec::new(),
        virtual_rows: None,
        scroll: None,
        bare: false,
    }
}

impl ListBox {
    /// `count` rows of `list`, each `row_height` tall, in place of plain rows.
    #[must_use]
    pub fn virtual_rows(mut self, list: VirtualList, count: usize, row_height: Pixels) -> Self {
        self.virtual_rows = Some((list, row_height * count as f32));
        self
    }

    /// No border and square corners: a list that is part of the panel around it.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// The handle plain rows scroll with, to read the position or scroll to a row. A virtual list
    /// scrolls with its own `ListHandle`.
    #[must_use]
    pub fn track_scroll(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }
}

impl ParentElement for ListBox {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

impl RenderOnce for ListBox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let edge = if self.bare { 0.0 } else { HAIRLINE };
        let frame = div().id(self.id).when(!self.bare, |el| {
            el.border(px(HAIRLINE))
                .border_color(colours::BORDER.hsla())
                .rounded(Space::S1.px())
        });
        match self.virtual_rows {
            // A virtual list takes the height it is given.
            Some((list, height)) => frame
                .h(height.min(self.max.px()) + px(edge) + px(edge))
                .overflow_hidden()
                .child(list)
                .into_any_element(),
            None => {
                let rows = frame
                    .flex()
                    .flex_col()
                    .max_h(self.max.px())
                    .overflow_y_scroll()
                    .children(self.rows);
                match self.scroll {
                    Some(scroll) => rows
                        .track_scroll(&scroll)
                        .thumbs_of(&scroll)
                        .into_any_element(),
                    None => rows.thumbs().into_any_element(),
                }
            }
        }
    }
}
