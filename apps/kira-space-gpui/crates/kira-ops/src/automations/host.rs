//! A window's dialog of one kind, shown while its slot in [`Dialogs`] is set.

use gpui::{App, AppContext as _, Context, Entity, Window};
use kira_core::view::dialog_host::{DialogHost, DialogView};
use kira_core::view::toasts::toast_error;

use super::dialogs::Dialogs;
use super::flow::Win;

pub(crate) trait Slot: DialogView + Sized + 'static {
    type Key: Clone + PartialEq + 'static;

    fn wanted(dialogs: &Dialogs) -> Option<Self::Key>;
    fn clear(dialogs: &mut Dialogs);
    fn build(key: Self::Key, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self;
}

/// Reports a failure whose dialog is gone.
pub(crate) fn lost(message: String, cx: &mut App) {
    if let Some(window) = cx.active_window() {
        toast_error(window.window_id(), message, cx);
    }
}

/// Empties `V`'s slot, which closes the dialog.
pub(crate) fn close<V: Slot>(dialogs: &Entity<Dialogs>, cx: &mut App) {
    dialogs.update(cx, |d, cx| {
        V::clear(d);
        cx.notify();
    });
}

pub(crate) fn host<V: Slot>(win: Win, window: &mut Window, cx: &mut App) -> Entity<DialogHost<V>> {
    let dialogs = Dialogs::of(&win.key, cx);
    cx.new(|cx| {
        let mut shown = None;
        cx.observe_in(
            &dialogs,
            window,
            move |host: &mut DialogHost<V>, dialogs, window, cx| {
                let wanted = V::wanted(dialogs.read(cx));
                if wanted == shown {
                    return;
                }
                shown.clone_from(&wanted);
                match wanted {
                    Some(key) => {
                        host.open(|_, window, cx| V::build(key, &win, window, cx), window, cx)
                    }
                    None => host.close(window, cx),
                }
            },
        )
        .detach();
        DialogHost::new(window, cx)
    })
}
