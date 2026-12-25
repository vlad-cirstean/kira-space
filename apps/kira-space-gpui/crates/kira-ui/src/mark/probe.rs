use gpui::{
    AnyElement, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, canvas, div,
};

use super::record;

/// Records its parent's box while the pointer is off `group`: the parent is drawn clear then.
pub(crate) fn clear(group: SharedString) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .group_hover(group, |style| style.invisible())
        .child(canvas(|_, _, _| {}, |bounds, (), _, _| record::clear(bounds)).size_full())
        .into_any_element()
}

/// Hides the mark around its parent while the pointer is off `group`.
pub(crate) fn hidden(group: SharedString) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .group_hover(group, |style| style.invisible())
        .child(canvas(|_, _, _| {}, |_, (), _, _| record::hide()).size_full())
        .into_any_element()
}
