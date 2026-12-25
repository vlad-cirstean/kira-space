//! A virtual list in a box as tall as its rows, up to a limit.

use gpui::{IntoElement, ParentElement as _, Pixels, Styled as _, div, px};
use kira_ui::Space;
use kira_ui::list::VirtualList;
use kira_ui::scale::HAIRLINE;
use kira_ui::tokens::colours;

pub(crate) fn virtual_box(
    list: VirtualList,
    rows: usize,
    row_height: Pixels,
    max: f32,
) -> impl IntoElement {
    div()
        .h((row_height * rows as f32).min(px(max)) + px(2.0 * HAIRLINE))
        .border(px(HAIRLINE))
        .border_color(colours::BORDER.hsla())
        .rounded(Space::S1.px())
        .overflow_hidden()
        .child(list)
}
