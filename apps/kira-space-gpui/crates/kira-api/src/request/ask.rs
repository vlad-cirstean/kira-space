//! The confirm questions the request tabs ask.

use gpui::{App, Window};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::format::join_sentences;

pub(crate) fn danger(title: String, sentences: &[&str], confirm_label: String) -> Question {
    Question {
        title,
        message: join_sentences(sentences),
        confirm_label,
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    }
}

/// Asks in this window; `run` on confirm, `refused` on any other answer.
pub(crate) fn confirm(
    question: Question,
    run: impl FnOnce(&mut App) + 'static,
    refused: impl FnOnce() + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(dialog) =
        OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
    else {
        return;
    };
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice != Choice::Confirm {
                    refused();
                    return;
                }
                run(cx);
            },
            cx,
        );
    });
}
