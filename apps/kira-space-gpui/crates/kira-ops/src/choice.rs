//! One pick among a few values, bound to a view.

use gpui::{AnyElement, Context, IntoElement as _, SharedString};
use kira_core::view::choice::choice as choice_group;
use kira_ui::forms::ToggleItem;

/// One value of a framed toggle row.
pub(crate) fn choice<V: 'static>(
    testid: impl Into<SharedString>,
    items: &[(&'static str, String)],
    selected: &str,
    set: impl Fn(&mut V, String, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let items = items
        .iter()
        .map(|(value, label)| ToggleItem {
            value: (*value).into(),
            label: label.clone().into(),
            icon: None,
        })
        .collect();
    choice_group(
        testid,
        items,
        selected.to_owned(),
        cx,
        move |view, value, cx| {
            set(view, value.to_string(), cx);
        },
    )
    .into_any_element()
}
