//! What the data views share.

use gpui::{AnyElement, App, Context, Entity, IntoElement as _, ParentElement as _, SharedString};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;
use kira_studio::connections::Connections;
use kira_studio::glossary::{Described, describe};
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::{mark, text};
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
/// The shown data outlived its connection; `testid-reconnect` brings it back.
pub(crate) fn stale_strip<V: 'static>(
    testid: &'static str,
    reconnect_testid: &'static str,
    label: Message,
    pending: bool,
    reconnect: fn(&mut V, &mut Context<V>),
    cx: &mut Context<V>,
) -> AnyElement {
    let view = cx.entity().downgrade();
    let button = action_button(reconnect_testid)
        .label(say(label, cx))
        .variant(ButtonVariant::DialogPrimary)
        .pending(pending)
        .on_press(move |_, cx| {
            view.update(cx, reconnect).ok();
        });
    let body = text(say(studio::COMMON_CONNECTION_LOST_DESCRIPTION, cx));
    let strip = alert(AlertVariant::Warn)
        .strip(true)
        .child(body)
        .child(button);
    mark(testid, strip).into_any_element()
}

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

/// The glossary line of a column's data type.
pub(crate) fn type_text(data_type: &str, cx: &App) -> Option<String> {
    Some(match describe(data_type)? {
        Described::Type(message) => say(message, cx).to_string(),
        Described::Array {
            element,
            of: Some(of),
        } => {
            let description = say(of, cx);
            let args = [
                ("element", Arg::from(element.as_str())),
                ("description", Arg::from(description.trim_end_matches('.'))),
            ];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_WITH_DESCRIPTION, &args, cx)
        }
        Described::Array { element, of: None } => {
            let args = [("element", Arg::from(element.as_str()))];
            say_with(studio::TYPE_GLOSSARY_ARRAY_OF_DESCRIPTION, &args, cx)
        }
    })
}
