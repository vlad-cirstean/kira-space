//! What the data views share.

use gpui::{App, Context, Entity, SharedString};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_studio::connections::Connections;
use serde_json::Value;

/// Writes `patch` into the saved state of the tab a view shows.
pub(crate) fn patch_tab(
    tabs: &Entity<TabsStore>,
    tab_id: &str,
    kind: &str,
    patch: &Value,
    cx: &mut App,
) {
    tabs.update(cx, |tabs, cx| {
        tabs.patch_tab_state(tab_id, kind, patch, true, cx);
    });
}

/// Connects, hands the outcome to the view and redraws it.
pub(crate) fn connect<V: 'static>(
    connection_id: &str,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, Result<(), String>, &mut Context<V>) + 'static,
) {
    let done = Connections::shared(cx).update(cx, |all, cx| all.connect(connection_id, cx));
    cx.spawn(async move |this, cx| {
        let result = done.await.map_err(|error| error.to_string());
        this.update(cx, |view, cx| {
            then(view, result, cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
    cx.notify();
}

/// The catalog text of `message`.
pub(crate) fn say(message: Message, cx: &App) -> SharedString {
    t(cx, message, &[]).into()
}

/// The text of a message with one `count` parameter.
pub(crate) fn counted(message: Message, count: i64, cx: &App) -> SharedString {
    t(cx, message, &[("count", Arg::from(count))]).into()
}

/// The catalog text of `message` with its parameters.
pub(crate) fn say_with(message: Message, args: &[(&str, Arg)], cx: &App) -> String {
    t(cx, message, args)
}
