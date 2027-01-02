//! What the app says once the data program was replaced or given up. Its queries are read again by
//! the hub; terminals and windows are the app's own and stay.

use gpui::App;
use kira_backend::relay::{DATA_LOST, DATA_RESTARTED};
use kira_core::text::t;
use kira_core::view::toasts::toast_lost;
use kira_i18n::messages::catalog::space;
use kira_query::hub;

pub(crate) fn watch(cx: &mut App) {
    hub::subscribe(DATA_RESTARTED, cx, |_, cx| {
        toast_lost(t(cx, space::DATA_PROGRAM_RESTARTED_TITLE, &[]), cx);
    })
    .detach();
    hub::subscribe(DATA_LOST, cx, |_, cx| {
        toast_lost(t(cx, space::DATA_PROGRAM_LOST_TITLE, &[]), cx);
    })
    .detach();
}
