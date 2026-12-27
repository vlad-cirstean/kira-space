//! A window's dialog of one kind, shown while its slot in [`Dialogs`] is set.

use gpui::{App, Context, Entity, Window};
use kira_core::view::dialog_host::{DialogHost, DialogView, follow_host};

use super::dialogs::Dialogs;
use super::flow::Win;

pub(crate) trait Slot: DialogView + Sized + 'static {
    type Key: Clone + PartialEq + 'static;

    fn wanted(dialogs: &Dialogs) -> Option<Self::Key>;
    fn clear(dialogs: &mut Dialogs);
    fn build(key: Self::Key, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self;
}

pub(crate) use kira_core::view::toasts::toast_lost as lost;

/// Empties `V`'s slot, which closes the dialog.
pub(crate) fn close<V: Slot>(dialogs: &Entity<Dialogs>, cx: &mut App) {
    dialogs.update(cx, |d, cx| {
        V::clear(d);
        cx.notify();
    });
}

pub(crate) fn host<V: Slot>(win: Win, window: &mut Window, cx: &mut App) -> Entity<DialogHost<V>> {
    let dialogs = Dialogs::of(&win.key, cx);
    let build =
        move |key, _, window: &mut Window, cx: &mut Context<V>| V::build(key, &win, window, cx);
    follow_host(&dialogs, V::wanted, build, window, cx)
}
