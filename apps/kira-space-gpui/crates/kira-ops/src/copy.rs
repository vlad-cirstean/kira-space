//! The copy buttons of these screens, as the web's `CopyIconButton` and `CopyLogButton`.

use gpui::{App, SharedString, Window};
use kira_core::announce;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ActionButton, Copied, CopyButton, action_button, copy_button};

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
    let copied = Copied::keyed(testid, window, cx);
    let label = if copied.read(cx).on() {
        common::COPY_COPIED_LOG_ANNOUNCE
    } else {
        common::ACTION_COPY_LOG_LABEL
    };
    action_button(testid)
        .icon("copy")
        .label(t(cx, label, &[]))
        .on_press(move |_, cx| {
            let said = t(cx, common::COPY_COPIED_LOG_ANNOUNCE, &[]);
            announce::copy(text(cx), said, cx);
            copied.update(cx, Copied::show);
        })
}
