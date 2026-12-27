//! The copy buttons of these screens, as the web's `CopyIconButton` and `CopyLogButton`.

use gpui::{App, SharedString, Window};
use kira_core::announce;
use kira_core::text::t;
use kira_core::view::copy::{CopyWords, worded_copy_button};
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ActionButton, CopyButton, copy_button};

/// An icon button that copies `value`.
pub(crate) fn copy_value_button(
    testid: &'static str,
    label: impl Into<SharedString>,
    value: String,
) -> CopyButton {
    copy_button(testid, label, move |_| value.clone()).on_copied(|_, cx| {
        announce::announce(t(cx, common::COPY_COPIED_ANNOUNCE, &[]), cx);
    })
}

/// A button that copies what `text` reads on the press; it says it did for a moment.
pub(crate) fn copy_log_button(
    testid: &'static str,
    text: impl Fn(&App) -> String + 'static,
    window: &mut Window,
    cx: &mut App,
) -> ActionButton {
    let words = CopyWords {
        label: common::ACTION_COPY_LOG_LABEL,
        copied: common::COPY_COPIED_LOG_ANNOUNCE,
        announce: common::COPY_COPIED_LOG_ANNOUNCE,
    };
    worded_copy_button(testid, testid, words, text, window, cx).icon("copy")
}
