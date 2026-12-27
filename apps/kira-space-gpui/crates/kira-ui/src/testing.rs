//! What the window tests of widgets share.

use gpui::{Modifiers, VisualTestContext};

use crate::mark::record;

/// The mark `id` as a new frame draws it.
pub(crate) fn drawn(cx: &mut VisualTestContext, id: &str) -> Option<record::Node> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    record::find(&record::tree(), id).cloned()
}

pub(crate) fn click(cx: &mut VisualTestContext, id: &str) {
    let node = drawn(cx, id).unwrap_or_else(|| panic!("{id} is drawn"));
    cx.simulate_click(node.bounds.center(), Modifiers::none());
    cx.run_until_parked();
}
