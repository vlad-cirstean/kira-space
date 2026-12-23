//! The confirm dialog's host, and the discard question closing dirty tabs asks through it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Context, Entity, IntoElement, Render, Subscription, Task, Window, div};
use kira_i18n::messages::catalog::common;
use kira_ui::overlay::{self, Tone as UiTone};

use super::layers::{LayerSlot, LayerStack, follow};
use crate::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use crate::tabs::store::{Discard, DiscardPrompt};
use crate::text::t;
use crate::windows::Done;

/// Draws the window's [`ConfirmDialog`] while a question is open.
pub struct ConfirmHost {
    dialog: Entity<ConfirmDialog>,
    layers: Entity<LayerStack>,
    slot: LayerSlot,
    _subscriptions: Vec<Subscription>,
}

impl ConfirmHost {
    pub fn new(
        dialog: Entity<ConfirmDialog>,
        layers: Entity<LayerStack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_in(&dialog, window, |this, dialog, window, cx| {
                let open = dialog.read(cx).is_open();
                this.slot.sync(open, &this.layers, window, cx);
                cx.notify();
            }),
            follow(&layers, cx),
        ];
        Self {
            dialog,
            layers,
            slot: LayerSlot::default(),
            _subscriptions: subscriptions,
        }
    }
}

impl Render for ConfirmHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (dialog, layers) = (self.dialog.clone(), &self.layers);
        let state = dialog.read(cx);
        if !state.is_open() {
            return div().into_any_element();
        }
        let mut view = overlay::confirm(
            state.title().to_owned(),
            state.message().to_owned(),
            state.confirm_label().to_owned(),
            t(cx, common::ACTION_CANCEL_LABEL, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .tone(match state.tone() {
            Tone::Danger => UiTone::Danger,
            Tone::Primary => UiTone::Primary,
        })
        .pending(state.busy())
        .error(state.error().to_owned())
        .top(self.slot.is_top(layers, cx));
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
        let question = Question {
            title: t(cx, common::TAB_DISCARD_TITLE, &[]),
            message: t(cx, common::TAB_DISCARD_BODY, &[("count", count.into())]),
            confirm_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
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

#[cfg(test)]
mod tests {
    use gpui::{Empty, TestAppContext};
    use jiff::Timestamp;
    use jiff::tz::TimeZone;
    use kira_i18n::format::system_locale;

    use super::*;
    use crate::clock::Clock;
    use crate::persisted::{MemoryStorage, Persisted};
    use crate::view::overlays::{OverlayRegistry, WindowOverlays};

    #[gpui::test]
    fn the_discard_question_goes_to_the_active_window_and_answers_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Clock::install(Timestamp::UNIX_EPOCH, TimeZone::UTC, system_locale(), cx);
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
