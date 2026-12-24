//! What the two history lists share.

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div, px};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::format::join_sentences;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_i18n::{Arg, format};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::{colours, lengths};

/// The backend trims a scope to this many entries.
pub(crate) const PER_SCOPE_LIMIT: usize = 30;

/// Asks before a history is emptied.
pub(crate) fn ask_clear(
    title: Message,
    body: Message,
    run: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(dialog) =
        OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
    else {
        return;
    };
    let body = t(cx, body, &[]);
    let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
    let question = Question {
        title: t(cx, title, &[]),
        message: join_sentences(&[&body, &irreversible]),
        confirm_label: t(cx, common::ACTION_CLEAR_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice == Choice::Confirm {
                    run(cx);
                }
            },
            cx,
        );
    });
}

pub(crate) fn delete_button(
    testid: &'static str,
    run: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    action_button(testid)
        .icon("trash")
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
        .tooltip(tooltip_card(t(cx, common::ACTION_DELETE_LABEL, &[])))
        .on_press(move |_, cx: &mut App| {
            cx.stop_propagation();
            run(cx);
        })
        .into_any_element()
}

/// The note under a list the backend has started to trim.
pub(crate) fn cap_note(
    testid: &'static str,
    note: Message,
    held: usize,
    cx: &App,
) -> Option<AnyElement> {
    if held < PER_SCOPE_LIMIT {
        return None;
    }
    let limit = format::count(kira_core::clock::Clock::locale(cx), PER_SCOPE_LIMIT as i64);
    let note = t(cx, note, &[("limit", Arg::from(limit))]);
    Some(
        mark(
            testid,
            div()
                .flex_none()
                .px(px(lengths::S_3))
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(note)),
        )
        .into_any_element(),
    )
}
