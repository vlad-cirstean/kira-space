//! Scrolling a box while something is dragged near its top or bottom edge.

use gpui::{ScrollHandle, Window, px};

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
