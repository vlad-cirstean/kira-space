//! The data tabs holding staged changes. The tab strip and the close question read it without
//! reaching into a view.

use std::collections::HashSet;

use gpui::{App, BorrowAppContext as _, Global, Subscription};
use kira_core::tabs::Redraw;

#[derive(Default)]
struct Dirty(HashSet<String>);

impl Global for Dirty {}

pub(crate) fn is_dirty(tab_id: &str, cx: &App) -> bool {
    cx.try_global::<Dirty>()
        .is_some_and(|d| d.0.contains(tab_id))
}

pub(crate) fn set(tab_id: &str, dirty: bool, cx: &mut App) {
    // Writing the global redraws every strip, so only a change writes.
    if is_dirty(tab_id, cx) == dirty {
        return;
    }
    cx.default_global::<Dirty>();
    cx.update_global::<Dirty, _>(|all, _| {
        if dirty {
            all.0.insert(tab_id.to_owned());
        } else {
            all.0.remove(tab_id);
        }
    });
}

pub(crate) fn watch(redraw: Redraw, cx: &mut App) -> Subscription {
    cx.observe_global::<Dirty>(move |cx| redraw(cx))
}
