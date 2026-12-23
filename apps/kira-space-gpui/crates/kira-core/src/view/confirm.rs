//! The confirm dialog's host, and the discard question closing dirty tabs asks through it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    App, Context, Entity, Global, IntoElement, Render, Subscription, Task, Window, WindowId, div,
};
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

/// The confirm dialog of each open window.
#[derive(Default)]
pub struct ConfirmDialogs(Rc<RefCell<BTreeMap<WindowId, Entity<ConfirmDialog>>>>);

impl Global for ConfirmDialogs {}

impl ConfirmDialogs {
    /// Sets the registry and the discard question that reads it. Once, at start.
    pub fn install(cx: &mut App) {
        let registry = Self::default();
        cx.set_global(Discard(Rc::new(DiscardAsk(registry.0.clone()))));
        cx.set_global(registry);
    }

    pub fn register(window: WindowId, dialog: Entity<ConfirmDialog>, cx: &App) {
        cx.global::<Self>().0.borrow_mut().insert(window, dialog);
    }

    pub fn unregister(window: WindowId, cx: &App) {
        cx.global::<Self>().0.borrow_mut().remove(&window);
    }
}

/// Asks the discard question in the window the user is in. Closing several dirty tabs asks it
/// once, with their count.
struct DiscardAsk(Rc<RefCell<BTreeMap<WindowId, Entity<ConfirmDialog>>>>);

impl DiscardPrompt for DiscardAsk {
    fn confirm(&self, count: usize, cx: &mut App) -> Task<bool> {
        let dialog = {
            let dialogs = self.0.borrow();
            cx.active_window()
                .and_then(|window| dialogs.get(&window.window_id()))
                .or_else(|| dialogs.values().next())
                .cloned()
        };
        let Some(dialog) = dialog else {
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
    use gpui::{AppContext as _, Empty, TestAppContext};
    use jiff::Timestamp;
    use jiff::tz::TimeZone;
    use kira_i18n::format::system_locale;

    use super::*;
    use crate::clock::Clock;

    #[gpui::test]
    fn the_discard_question_goes_to_the_active_window_and_answers_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            Clock::install(Timestamp::UNIX_EPOCH, TimeZone::UTC, system_locale(), cx);
            ConfirmDialogs::install(cx);
        });
        let window = cx.add_window(|_, _| Empty);
        let dialog = cx.new(|_| ConfirmDialog::default());
        let id = window.window_id();
        cx.update(|cx| ConfirmDialogs::register(id, dialog.clone(), cx));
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
