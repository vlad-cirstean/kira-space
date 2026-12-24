//! A window's holder of one dialog that has its own model: it makes the model on open, drops it on
//! close and keeps the dialog's place in the overlay stack. A slice's window host.

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Empty, Entity, IntoElement, Render,
    Subscription, WeakEntity, Window,
};

use super::confirm::ask_discard;
use super::layers::{HostLayers, LayerSlot};
use crate::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::overlay::Dialog;

/// The model and view of a dialog a [`DialogHost`] shows.
pub trait DialogView: Render {
    /// Whether no other overlay lies over the dialog; told before each draw.
    fn set_top(&mut self, top: bool);
}

pub struct DialogHost<V: DialogView> {
    open: Option<(Entity<V>, Subscription)>,
    slot: LayerSlot,
    layers: HostLayers,
}

impl<V: DialogView> DialogHost<V> {
    pub fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            open: None,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
        }
    }

    /// Shows the dialog `build` makes, over any it holds. The model closes itself through the
    /// handle it is given.
    pub fn open(
        &mut self,
        build: impl FnOnce(WeakEntity<Self>, &mut Window, &mut Context<V>) -> V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = cx.entity().downgrade();
        let view = cx.new(|cx| build(host, window, cx));
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        self.open = Some((view, subscription));
        self.layer(true, window, cx);
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.layer(false, window, cx);
    }

    fn layer(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.layers.sync(&mut self.slot, shown, window, cx);
        cx.notify();
    }
}

impl<V: DialogView> Render for DialogHost<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((view, _)) = &self.open else {
            return Empty.into_any_element();
        };
        let top = self.layers.is_top(&self.slot, cx);
        view.update(cx, |view, _| view.set_top(top));
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box.
        view.clone().into_any_element()
    }
}

/// The `on_discard` of a dialog with unsaved input: asks, then closes its host.
pub fn discard_and_close<V: DialogView>(
    host: WeakEntity<DialogHost<V>>,
) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
    move |window, cx| {
        let host = host.clone();
        let handle = window.window_handle();
        ask_discard(window, cx, move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    host.update(cx, |host, cx| host.close(window, cx)).ok();
                })
                .ok();
        });
    }
}

/// Closes through `close`; a dirty draft asks before it is discarded.
pub fn guarded<V: 'static>(
    view: Dialog,
    close: impl Fn(&mut V, &mut Window, &mut Context<V>) + Copy + 'static,
    cx: &Context<V>,
) -> Dialog {
    let pressed = cx.entity().downgrade();
    let discard = pressed.clone();
    view.on_close(move |window, cx| {
        pressed.update(cx, |this, cx| close(this, window, cx)).ok();
    })
    .on_discard(move |window, cx| {
        let discard = discard.clone();
        let handle = window.window_handle();
        ask_discard(window, cx, move |cx| run_later(discard, handle, cx, close));
    })
}

/// Runs `run` on `owner` in its window, after the current update: for a close asked from inside
/// the dialog it closes.
pub fn run_later<V: 'static>(
    owner: WeakEntity<V>,
    handle: AnyWindowHandle,
    cx: &mut App,
    run: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    cx.defer(move |cx| {
        handle
            .update(cx, |_, window, cx| {
                owner.update(cx, |this, cx| run(this, window, cx)).ok();
            })
            .ok();
    });
}

/// The Discard and Save buttons of a file dialog.
pub struct SaveFooter {
    pub discard_testid: &'static str,
    pub save_testid: &'static str,
    pub dirty: bool,
    pub can_save: bool,
    pub saving: bool,
}

impl SaveFooter {
    pub fn on<V: 'static>(
        self,
        surface: Dialog,
        discard: fn(&mut V, &mut Window, &mut Context<V>),
        save: fn(&mut V, &mut Context<V>),
        cx: &Context<V>,
    ) -> Dialog {
        let (on_discard, on_save) = (cx.weak_entity(), cx.weak_entity());
        surface
            .footer(
                action_button(self.discard_testid)
                    .label(t(cx, common::ACTION_DISCARD_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.dirty)
                    .on_press(move |window, cx| {
                        on_discard
                            .update(cx, |view, cx| discard(view, window, cx))
                            .ok();
                    }),
            )
            .footer(
                action_button(self.save_testid)
                    .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.can_save)
                    .pending(self.saving)
                    .on_press(move |_, cx| {
                        on_save.update(cx, |view, cx| save(view, cx)).ok();
                    }),
            )
    }
}
