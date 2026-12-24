//! One saved query of a list: apply it, pin it, rename or delete it.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::{mark, text};
use kira_wire::model::SavedQuery;

use crate::view::say;

/// What a press of one row does, in the view that holds the list.
pub(crate) type Act<V> = fn(&mut V, SavedQuery, &mut Window, &mut Context<V>);

pub(crate) struct Acts<V> {
    pub apply: Act<V>,
    pub pin: Act<V>,
    /// `None`: entries have no name to change.
    pub rename: Option<Act<V>>,
    pub delete: Act<V>,
}

/// The row marked `testid`; `at` tells its controls apart.
pub(crate) fn saved_row<V: 'static>(
    testid: &'static str,
    at: usize,
    entry: &SavedQuery,
    acts: Acts<V>,
    cx: &mut Context<V>,
) -> AnyElement {
    let press = |act: Act<V>| {
        let (view, entry) = (cx.entity(), entry.clone());
        move |window: &mut Window, cx: &mut gpui::App| {
            let entry = entry.clone();
            view.update(cx, |view, cx| act(view, entry, window, cx));
        }
    };
    let apply = press(acts.apply);
    let label = div()
        .id((testid, at))
        .flex_1()
        .child(text(entry.name.clone()))
        .on_click(move |_, window, cx| apply(window, cx));
    let tool = |id: &str, icon: &'static str, label, act: Act<V>| {
        action_button(format!("{id}-{at}"))
            .icon(icon)
            .name(label)
            .variant(ButtonVariant::Toolbar)
            .on_press(press(act))
    };
    let star = if entry.pinned {
        "star-full"
    } else {
        "star-empty"
    };
    let row = div()
        .flex()
        .items_center()
        .gap_1()
        .child(tool(
            "saved-entry-pin",
            star,
            say(studio::SAVED_LIST_PIN_TOOLTIP, cx),
            acts.pin,
        ))
        .child(label)
        .children(acts.rename.map(|rename| {
            let label = say(common::ACTION_RENAME_LABEL, cx);
            tool("saved-entry-rename", "edit", label, rename)
        }))
        .child(tool(
            "saved-entry-delete",
            "trash",
            say(common::ACTION_DELETE_LABEL, cx),
            acts.delete,
        ));
    mark(testid, row).into_any_element()
}
