//! What a drag needs: scrolling near a box's top or bottom edge, the label that follows the
//! pointer and the line at the drop place.

use gpui::{Div, ParentElement as _, ScrollHandle, SharedString, Styled as _, Window, div, px};

use crate::mark::text;
use crate::scale::Space;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{Colour, colours, lengths};

/// What follows the pointer while a row or a tab is dragged.
pub fn drag_ghost(label: impl Into<SharedString>) -> Div {
    div()
        .px(px(lengths::S_4))
        .h(px(lengths::H_MD))
        .bg(colours::BG_ELEVATED.hsla())
        .text_color(colours::FG.hsla())
        .text_scale(TextSize::Md)
        .child(text(label))
}

/// The line where a drop would land, across the top or bottom of the `relative` row it is in.
pub fn drop_line(after: bool, colour: Colour) -> Div {
    let line = div()
        .absolute()
        .left_0()
        .right_0()
        .h(Space::S1.px())
        .bg(colour.hsla());
    if after { line.bottom_0() } else { line.top_0() }
}

/// How near an edge a drag scrolls, and by how much a frame.
const EDGE: f32 = 56.;
const STEP: f32 = 14.;

/// One frame of edge scrolling for the box of `scroll`, asking for the next one while it moves.
/// False when the pointer is not near an edge or the box is at its end.
pub fn edge_scroll(scroll: &ScrollHandle, window: &mut Window) -> bool {
    let pointer = window.mouse_position();
    let bounds = scroll.bounds();
    if !bounds.contains(&pointer) {
        return false;
    }
    let step = if pointer.y < bounds.top() + px(EDGE) {
        px(STEP)
    } else if pointer.y > bounds.bottom() - px(EDGE) {
        px(-STEP)
    } else {
        return false;
    };
    let mut offset = scroll.offset();
    let next = (offset.y + step).clamp(-scroll.max_offset().y, px(0.));
    if next == offset.y {
        return false;
    }
    offset.y = next;
    scroll.set_offset(offset);
    window.request_animation_frame();
    true
}
