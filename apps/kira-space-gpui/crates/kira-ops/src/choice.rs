//! One pick among a few values, bound to a view.

use gpui::{AnyElement, Context, IntoElement as _, SharedString};
use kira_ui::forms::{ToggleItem, ToggleSize, ToggleVariant, toggle_group};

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
    toggle_group(testid, items, vec![SharedString::from(selected.to_owned())])
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
        .on_change(move |chosen: Vec<SharedString>, _, cx| {
            // A press on the chosen one keeps it.
            if let Some(value) = chosen.first().map(ToString::to_string) {
                weak.update(cx, |this, cx| set(this, value, cx)).ok();
            }
        })
        .into_any_element()
}
