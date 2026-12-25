use gpui::{
    AnyElement, Bounds, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, canvas, div,
};

use super::record;

/// A cover over its parent that runs `on_paint` with its box while the pointer is off `group`.
fn off_group(group: SharedString, on_paint: impl FnOnce(Bounds<Pixels>) + 'static) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .group_hover(group, |style| style.invisible())
        .child(canvas(|_, _, _| {}, |bounds, (), _, _| on_paint(bounds)).size_full())
        .into_any_element()
}

/// Records its parent's box while the pointer is off `group`: the parent is drawn clear then.
pub(crate) fn clear(group: SharedString) -> AnyElement {
    off_group(group, record::clear)
}

/// Hides the mark around its parent while the pointer is off `group`.
pub(crate) fn hidden(group: SharedString) -> AnyElement {
    off_group(group, |_| record::hide())
}
