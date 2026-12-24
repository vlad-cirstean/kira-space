//! What the data views share.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, div, px,
};
use kira_core::stores::Shared;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::Connections;
use kira_studio::glossary::{Described, describe};
use kira_studio::path;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::{icon, mark, text};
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

/// The head of a connection view: a band in the connection's colour, the tinted `glyph`, the path
/// above the target, then what the view says about it.
pub(crate) fn view_head(
    connection_id: &str,
    path: &str,
    glyph: &'static str,
    rest: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let mut head = div().flex().items_center().gap_2().px_2().h(px(28.0));
    let all = Shared::<Connections>::try_get(cx);
    let record = all
        .as_ref()
        .and_then(|all| all.read(cx).record(connection_id));
    let connection = record.map(|r| r.name.clone());
    let tinted = record.and_then(|r| {
        let (rest, _) = band(&r.color)?;
        Some((r.color.clone(), hue(&r.color)?, rest))
    });
    if let Some((name, colour, rest)) = &tinted {
        let glyph = div()
            .flex_none()
            .text_color(colour.hsla())
            .child(icon(glyph));
        head = head
            .bg(rest.hsla())
            .child(mark(format!("hue-icon-{name}"), glyph));
    }
    let parts: Vec<String> = connection.into_iter().chain(path::parents(path)).collect();
    if !parts.is_empty() {
        head = head.child(text(format!("{} / ", parts.join(" / "))));
    }
    let hue = tinted.map_or_else(String::new, |(name, ..)| name);
    mark("view-head", head.children(rest))
        .data("hue", hue)
        .into_any_element()
}

/// What a tree node kind is called.
pub(crate) fn node_kind_label(kind: &str, cx: &App) -> SharedString {
    let message = match kind {
        "connection" => common::FIELD_CONNECTION_LABEL,
        "database" => studio::PROJECT_CONNECTION_DIALOG_DATABASE_LABEL,
        "schema" => studio::COMMON_NODE_KIND_SCHEMA_LABEL,
        "table" => studio::DEFINITION_TABLE_LABEL,
        "view" => common::VIEW_LABEL,
        "matview" => studio::COMMON_NODE_KIND_MATVIEW_LABEL,
        "function" => studio::COMMON_NODE_KIND_FUNCTION_LABEL,
        "sequence" => studio::COMMON_NODE_KIND_SEQUENCE_LABEL,
        "column" => studio::PROJECT_CONNECTION_DIALOG_COLUMN_PLACEHOLDER,
        "collection" => common::COLLECTION_LABEL,
        "namespace" => studio::COMMON_NODE_KIND_NAMESPACE_LABEL,
        "key" => common::FIELD_KEY_LABEL,
        "topic" => studio::COMMON_NODE_KIND_TOPIC_LABEL,
        "partition" => studio::COMMON_NODE_KIND_PARTITION_LABEL,
        "consumerGroup" => studio::COMMON_NODE_KIND_CONSUMER_GROUP_LABEL,
        "queue" => studio::COMMON_NODE_KIND_QUEUE_LABEL,
        "bucket" => studio::COMMON_NODE_KIND_BUCKET_LABEL,
        "prefix" => studio::COMMON_NODE_KIND_PREFIX_LABEL,
        "object" => studio::COMMON_NODE_KIND_OBJECT_LABEL,
        other => return other.to_owned().into(),
    };
    say(message, cx)
}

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
