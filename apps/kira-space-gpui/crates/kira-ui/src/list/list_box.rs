//! A bordered box around a list, as tall as its rows up to a limit.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    RenderOnce, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::VirtualList;
use crate::ScrollThumbs as _;
use crate::scale::{HAIRLINE, Height, Space};
use crate::tokens::colours;

#[derive(IntoElement)]
pub struct ListBox {
    id: ElementId,
    max: Height,
    rows: Vec<AnyElement>,
    virtual_rows: Option<(VirtualList, Pixels)>,
}

/// Its children are plain rows and scroll past `max`.
pub fn list_box(id: impl Into<ElementId>, max: Height) -> ListBox {
    ListBox {
        id: id.into(),
        max,
        rows: Vec::new(),
        virtual_rows: None,
    }
}

impl ListBox {
    /// `count` rows of `list`, each `row_height` tall, in place of plain rows.
    #[must_use]
    pub fn virtual_rows(mut self, list: VirtualList, count: usize, row_height: Pixels) -> Self {
        self.virtual_rows = Some((list, row_height * count as f32));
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
        let frame = div()
            .id(self.id)
            .border(px(HAIRLINE))
            .border_color(colours::BORDER.hsla())
            .rounded(Space::S1.px());
        match self.virtual_rows {
            // A virtual list takes the height it is given.
            Some((list, height)) => frame
                .h(height.min(self.max.px()) + px(HAIRLINE) + px(HAIRLINE))
                .overflow_hidden()
                .child(list)
                .into_any_element(),
            None => frame
                .flex()
                .flex_col()
                .max_h(self.max.px())
                .overflow_y_scroll()
                .children(self.rows)
                .thumbs()
                .into_any_element(),
        }
    }
}
