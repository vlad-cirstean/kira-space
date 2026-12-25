//! The confirm dialog's host, and the discard question closing dirty tabs asks through it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Context, IntoElement, Render, Task, Window, WindowId, div};
use kira_i18n::messages::catalog::common;
use kira_ui::overlay::{self, Tone as UiTone};

use super::dialog_host::run_later;
use super::layers::{LayerHost, Opens};
use super::overlays::OverlayRegistry;
use crate::dialogs::confirm::{Asked, Choice, ConfirmDialog, Question, Tone};
use crate::log;
use crate::tabs::store::{Discard, DiscardPrompt};
use crate::text::t;
use crate::windows::Done;

/// Draws the window's [`ConfirmDialog`] while a question is open.
pub type ConfirmHost = LayerHost<ConfirmDialog>;

impl Opens for ConfirmDialog {
    fn is_open(&self) -> bool {
        self.is_open()
    }
}

impl Render for ConfirmHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (dialog, layers) = (self.model.clone(), &self.layers);
        let state = dialog.read(cx);
        if !state.is_open() {
            return div().into_any_element();
        }
        let mut view = overlay::confirm(
            state.title().to_owned(),
            state.message().to_owned(),
            state.confirm_label().to_owned(),
            // No Cancel button, as the web: the X and Escape cancel.
            "",
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .tone(match state.tone() {
            Tone::Danger => UiTone::Danger,
            Tone::Primary => UiTone::Primary,
        })
        .pending(state.busy())
        .error(state.error().to_owned())
        .top(self.slot.is_top(layers, cx))
        .question(state.question());
        if let Some(ids) = state.ids() {
            view = view.ids(ids.clone());
        }
        if !state.secondary_label().is_empty() {
            view = view.secondary(state.secondary_label().to_owned());
        }
        let (accept, secondary, cancel) = (dialog.clone(), dialog.clone(), dialog);
        view.on_confirm(move |_, cx| accept.update(cx, |d, cx| d.accept(cx)))
            .on_secondary(move |_, cx| secondary.update(cx, |d, cx| d.accept_secondary(cx)))
            .on_cancel(move |_, cx| cancel.update(cx, |d, cx| d.cancel(cx)))
            .into_any_element()
    }
}

/// Sets the discard question closing dirty tabs asks, answered in the window the user is in.
pub(super) fn install_discard(overlays: super::overlays::Map, cx: &mut App) {
    cx.set_global(Discard(Rc::new(DiscardAsk(overlays))));
}

/// Asks the discard question. Closing several dirty tabs asks it once, with their count.
struct DiscardAsk(super::overlays::Map);

impl DiscardPrompt for DiscardAsk {
    fn confirm(&self, count: usize, cx: &mut App) -> Task<bool> {
        let Some(dialog) = super::overlays::active(&self.0, cx).map(|o| o.confirm) else {
            return Task::ready(false);
        };
        let question = Question::discard(
            t(cx, common::TAB_DISCARD_TITLE, &[]),
            t(cx, common::TAB_DISCARD_BODY, &[("count", count.into())]),
            cx,
        );
        let (done, agreed) = (Done::new(), Rc::new(Cell::new(false)));
        let (finish, answer) = (done.clone(), agreed.clone());
        dialog.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, _| {
                    answer.set(choice == Choice::Confirm);
                    finish.finish();
                },
                cx,
            );
        });
        cx.spawn(async move |_| {
            done.await;
            agreed.get()
        })
    }
}

/// Asks in the confirm dialog of the window `window_id`. `yes` runs on confirm, after the dialog's
/// own update, so it may close what asked or ask again. A window with no overlay host drops the
/// question.
pub fn ask(
    question: impl Into<Asked>,
    window_id: WindowId,
    cx: &mut App,
    yes: impl FnOnce(&mut App) + 'static,
) {
    ask_either(question, window_id, cx, move |agreed, cx| {
        if agreed {
            yes(cx);
        }
    });
}

/// [`ask`] for a caller that acts on a no too: `answer` runs once with the verdict. `false` when no
/// question could be asked, so `answer` never runs.
pub fn ask_either(
    question: impl Into<Asked>,
    window_id: WindowId,
    cx: &mut App,
    answer: impl FnOnce(bool, &mut App) + 'static,
) -> bool {
    let Some(overlays) = OverlayRegistry::of(window_id, cx) else {
        log::warn("confirm", "no overlay host, question dropped", None);
        return false;
    };
    let answer = move |choice: Choice, cx: &mut App| answer(choice == Choice::Confirm, cx);
    overlays
        .confirm
        .update(cx, |dialog, cx| dialog.ask(question, answer, cx));
    true
}

/// [`ask`] for a view: `yes` runs on the view that asked, in its window. A closed window or view
/// has nothing left to act on.
pub fn ask_view<V: 'static>(
    question: impl Into<Asked>,
    window: &Window,
    cx: &mut Context<V>,
    yes: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    ask_either_view(question, window, cx, |view, agreed, window, cx| {
        if agreed {
            yes(view, window, cx);
        }
    });
}

/// [`ask_either`] for a view, as [`ask_view`].
pub fn ask_either_view<V: 'static>(
    question: impl Into<Asked>,
    window: &Window,
    cx: &mut Context<V>,
    answer: impl FnOnce(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
) -> bool {
    let handle = window.window_handle();
    let view = cx.weak_entity();
    ask_either(question, handle.window_id(), cx, move |agreed, cx| {
        run_later(view, handle, cx, move |view, window, cx| {
            answer(view, agreed, window, cx);
        });
    })
}

/// The question a dirty dialog asks before Escape or its X throws the typed text away.
pub fn ask_discard(window: &Window, cx: &mut App, yes: impl FnOnce(&mut App) + 'static) {
    let title = t(cx, common::DISCARD_TITLE, &[]);
    let message = t(cx, common::DISCARD_BODY, &[]);
    ask_discard_saying(title, message, window, cx, yes);
}

/// As `ask_discard`, naming what would be lost.
pub fn ask_discard_saying(
    title: String,
    message: String,
    window: &Window,
    cx: &mut App,
    yes: impl FnOnce(&mut App) + 'static,
) {
    let question = Question::discard(title, message, cx);
    ask(question, window.window_handle().window_id(), cx, yes);
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Empty, Entity, TestAppContext};

    use super::*;
    use crate::clock::Clock;
    use crate::persisted::{MemoryStorage, Persisted};
    use crate::view::layers::LayerStack;
    use crate::view::overlays::{OverlayRegistry, WindowOverlays};

    fn ask(dialog: &Entity<ConfirmDialog>, tone: Tone, seen: &Seen, cx: &mut App) {
        let question = Question {
            title: "t".into(),
            message: "m".into(),
            confirm_label: "ok".into(),
            tone,
            secondary_label: String::new(),
            run: None,
        };
        let (seen, again) = (seen.clone(), dialog.clone());
        dialog.update(cx, |d, cx| {
            d.ask(
                question,
                move |choice, cx| {
                    seen.borrow_mut().push(choice);
                    if tone == Tone::Primary {
                        ask(&again, Tone::Danger, &seen, cx);
                    }
                },
                cx,
            );
        });
    }

    type Seen = Rc<std::cell::RefCell<Vec<Choice>>>;

    /// A primary question opens on its confirm button, a destructive one does not, also when it
    /// follows straight on the first.
    #[gpui::test]
    fn enter_confirms_a_primary_question_and_not_the_destructive_one_after_it(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            Clock::install_fixed(0, cx);
        });
        let dialog = cx.new(|_| ConfirmDialog::default());
        let seen = Seen::default();
        let shown = dialog.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let layers = LayerStack::new(cx);
            ConfirmHost::new(shown, layers, window, cx)
        });
        cx.update(|_, cx| ask(&dialog, Tone::Primary, &seen, cx));
        cx.run_until_parked();

        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), [Choice::Confirm]);

        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), [Choice::Confirm, Choice::Cancel]);
    }

    #[gpui::test]
    fn the_discard_question_goes_to_the_active_window_and_answers_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Clock::install_fixed(0, cx);
            OverlayRegistry::install(cx);
            cx.set_global(Persisted(Rc::new(MemoryStorage::new(Default::default()))));
        });
        let window = cx.add_window(|_, _| Empty);
        let overlays = cx.update(WindowOverlays::new);
        let dialog = overlays.confirm.clone();
        let id = window.window_id();
        cx.update(|cx| OverlayRegistry::register(id, overlays, cx));
        let discard = cx.update(|cx| cx.global::<Discard>().clone());

        let asked = cx.update(|cx| discard.0.confirm(3, cx));
        dialog.read_with(cx, |d, _| {
            assert!(d.is_open());
            assert!(d.message().starts_with('3'), "{}", d.message());
        });
        dialog.update(cx, |d, cx| d.accept(cx));
        cx.run_until_parked();
        assert!(cx.foreground_executor().block_test(asked));

        let declined = cx.update(|cx| discard.0.confirm(1, cx));
        dialog.update(cx, |d, cx| d.cancel(cx));
        cx.run_until_parked();
        assert!(!cx.foreground_executor().block_test(declined));
        assert!(!dialog.read_with(cx, |d, _| d.is_open()));
    }
}
