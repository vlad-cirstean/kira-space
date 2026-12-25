use gpui::{
    AnyElement, Bounds, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Styled as _, canvas, div,
};

use super::record;

/// Records its parent's box while the pointer is off `group`: the parent is drawn clear then.
pub(crate) fn clear(group: SharedString) -> AnyElement {
    off_group(group, |bounds| record::clear(bounds))
}

/// Hides the mark around its parent while the pointer is off `group`.
pub(crate) fn hidden(group: SharedString) -> AnyElement {
    off_group(group, |_| record::hide())
}

/// Runs `painted` with the parent's box on each frame that finds the pointer off `group`.
fn off_group(group: SharedString, painted: fn(Bounds<Pixels>)) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .group_hover(group, |style| style.invisible())
        .child(canvas(|_, _, _| {}, move |bounds, (), _, _| painted(bounds)).size_full())
        .into_any_element()
}
