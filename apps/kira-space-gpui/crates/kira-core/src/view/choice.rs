//! Controls of one value bound to a view: the framed toggle row and the checkbox.

use gpui::{App, Context, SharedString, Window};
use kira_ui::forms::{
    FormCheckbox, ToggleGroup, ToggleItem, ToggleSize, ToggleVariant, form_checkbox, single_pick,
};

/// One value of several as a framed row of toggles.
pub fn framed_pick(
    testid: impl Into<SharedString>,
    items: Vec<ToggleItem>,
    selected: impl Into<SharedString>,
    pick: impl Fn(SharedString, &mut Window, &mut App) + 'static,
) -> ToggleGroup {
    single_pick(testid, items, selected, pick)
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
}

/// [`framed_pick`] writing the picked value into the view.
pub fn choice<V: 'static>(
    testid: impl Into<SharedString>,
    items: Vec<ToggleItem>,
    selected: impl Into<SharedString>,
    cx: &Context<V>,
    set: impl Fn(&mut V, SharedString, &mut Context<V>) + 'static,
) -> ToggleGroup {
    let view = cx.weak_entity();
    framed_pick(testid, items, selected, move |value, _, cx| {
        view.update(cx, |view, cx| set(view, value, cx)).ok();
    })
}

/// A checkbox writing its new state into the view.
pub fn view_checkbox<V: 'static>(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    cx: &Context<V>,
    set: impl Fn(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
) -> FormCheckbox {
    let view = cx.weak_entity();
    form_checkbox(testid, label)
        .checked(checked)
        .on_change(move |checked, window, cx| {
            view.update(cx, |view, cx| set(view, checked, window, cx))
                .ok();
        })
}
