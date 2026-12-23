//! What the data views share.

use gpui::{App, SharedString};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::message::Message;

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
