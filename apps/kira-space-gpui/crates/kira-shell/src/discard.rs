//! The question a dirty dialog asks before Escape or its X throws the typed text away.

use gpui::{App, Window};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::messages::catalog::common;

pub(crate) fn ask_discard(window: &Window, cx: &mut App, yes: impl FnOnce(&mut App) + 'static) {
    let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
        return;
    };
    let question = Question {
        title: t(cx, common::DISCARD_TITLE, &[]),
        message: t(cx, common::DISCARD_BODY, &[]),
        confirm_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    let answer = move |choice: Choice, cx: &mut App| {
        if choice == Choice::Confirm {
            // The confirm dialog is mid-update here.
            cx.defer(yes);
        }
    };
    overlays
        .confirm
        .update(cx, |dialog, cx| dialog.ask(question, answer, cx));
}
