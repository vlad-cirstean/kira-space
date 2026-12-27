//! A copy button with a word of its own, which says it copied for a moment.

use gpui::{App, SharedString, Window};
use kira_i18n::message::Message;
use kira_ui::controls::{ActionButton, Copied, action_button};

use crate::announce;
use crate::text::t;

/// The button's label, its label while the copy shows, and what a screen reader hears.
pub struct CopyWords {
    pub label: Message,
    pub copied: Message,
    pub announce: Message,
}

/// Copies what `text` reads on the press. `key` holds the mark, so it outlives a changing id.
pub fn worded_copy_button(
    testid: &'static str,
    key: impl Into<SharedString>,
    words: CopyWords,
    text: impl Fn(&App) -> String + 'static,
    window: &mut Window,
    cx: &mut App,
) -> ActionButton {
    let copied = Copied::keyed(key, window, cx);
    let label = if copied.read(cx).on() {
        words.copied
    } else {
        words.label
    };
    action_button(testid)
        .label(t(cx, label, &[]))
        .on_press(move |_, cx| {
            let said = t(cx, words.announce, &[]);
            announce::copy(text(cx), said, cx);
            copied.update(cx, Copied::show);
        })
}
