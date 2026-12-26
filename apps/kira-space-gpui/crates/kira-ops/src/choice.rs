//! One pick among a few values, bound to a view.

use gpui::{AnyElement, App, Context, IntoElement as _, SharedString, Window};
use kira_ui::forms::{ToggleItem, ToggleSize, ToggleVariant, single_pick};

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
    let weak = cx.weak_entity();
    let pick = move |value: SharedString, _: &mut Window, cx: &mut App| {
        weak.update(cx, |this, cx| set(this, value.to_string(), cx))
            .ok();
    };
    single_pick(testid, items, selected.to_owned(), pick)
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
        .into_any_element()
}
