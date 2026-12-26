//! A window's holder of one dialog that has its own model: it makes the model on open, drops it on
//! close and keeps the dialog's place in the overlay stack. A slice's window host.

use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Empty, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, Modifiers, ModifiersChangedEvent, ParentElement as _,
    Render, RenderOnce, SharedString, Styled as _, Subscription, WeakEntity, Window, div,
};
use gpui_component::dialog::Confirm;
use gpui_component::input::Enter;

use super::confirm::ask_discard;
use super::layers::{HostLayers, LayerSlot};
use crate::dialogs::confirm::Tone;
use crate::shortcuts::{ShortcutId, chord};
use crate::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_ui::overlay::{Dialog, dialog};

/// A dialog with the shared close button label.
pub fn framed(testid: impl Into<SharedString>, title: impl Into<SharedString>, cx: &App) -> Dialog {
    dialog(testid, title, t(cx, common::ACTION_CLOSE_LABEL, &[]))
}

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

type Submit = Rc<dyn Fn(&mut Window, &mut App)>;

/// A dialog that Mod+Enter submits, whatever holds the focus. A held chord submits once.
#[derive(IntoElement)]
pub struct Submits {
    surface: Dialog,
    submit: Submit,
    save_chord: bool,
}

impl Submits {
    /// Mod+S submits too, as in a file dialog.
    #[must_use]
    pub fn or_save_chord(mut self) -> Self {
        self.save_chord = true;
        self
    }
}

/// `surface` with `submit` on Mod+Enter. `submit` checks readiness itself, as for the button.
pub fn submits<V: 'static>(
    surface: Dialog,
    submit: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &Context<V>,
) -> Submits {
    let view = cx.weak_entity();
    Submits {
        surface,
        submit: Rc::new(move |window, cx| {
            view.update(cx, |view, cx| submit(view, window, cx)).ok();
        }),
        save_chord: false,
    }
}

impl RenderOnce for Submits {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let save_chord = self.save_chord;
        // The chord answered and not yet released. It lives as long as the dialog is drawn.
        let spent = window.use_keyed_state("dialog-submit", cx, |_, _| false);
        let (on_key, on_enter, on_confirm, on_up, on_modifiers) = (
            (spent.clone(), self.submit.clone()),
            (spent.clone(), self.submit.clone()),
            (spent.clone(), self.submit),
            spent.clone(),
            spent,
        );
        div()
            .absolute()
            .inset_0()
            // Before the focused element, so a button or a field does not take the chord first.
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.modifiers != Modifiers::secondary_key(cx)
                    || !(key.key == "enter" || save_chord && key.key == "s")
                {
                    return;
                }
                cx.stop_propagation();
                let (spent, submit) = &on_key;
                // X11 sends a repeat as a new press without `is_held`, and no release before it.
                if event.is_held || *spent.read(cx) {
                    return;
                }
                // macOS sends no release while Cmd is down, and marks its repeats.
                spent.update(cx, |spent, _| *spent = !cfg!(target_os = "macos"));
                submit(window, cx);
            })
            // A text field and a select bind the chord to their own action, which runs before any
            // key listener. The action does not say whether the key is held.
            .capture_action(move |enter: &Enter, window, cx| {
                if enter.secondary {
                    submit_action(&on_enter, window, cx);
                }
            })
            .capture_action(move |confirm: &Confirm, window, cx| {
                if confirm.secondary {
                    submit_action(&on_confirm, window, cx);
                }
            })
            .on_key_up(move |event: &KeyUpEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "s") {
                    on_up.update(cx, |spent, _| *spent = false);
                }
            })
            .on_modifiers_changed(move |event: &ModifiersChangedEvent, _, cx| {
                if !event.modifiers.secondary(cx) {
                    on_modifiers.update(cx, |spent, _| *spent = false);
                }
            })
            .child(self.surface)
    }
}

/// Submits for an action that carries the chord, once until the key is released.
fn submit_action((spent, submit): &(Entity<bool>, Submit), window: &mut Window, cx: &mut App) {
    cx.stop_propagation();
    if *spent.read(cx) {
        return;
    }
    spent.update(cx, |spent, _| *spent = true);
    submit(window, cx);
}

/// A dialog footer's main button, without a chord. One that [`submits`] takes [`SubmitFooter`].
pub fn primary_button(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    tone: Tone,
) -> ActionButton {
    let variant = match tone {
        Tone::Primary => ButtonVariant::DialogPrimary,
        Tone::Danger => ButtonVariant::DialogDanger,
    };
    footer_button(testid, label, variant)
}

fn footer_button(
    testid: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
) -> ActionButton {
    action_button(testid.into())
        .label(label.into())
        .variant(variant)
        .size(ButtonSize::KiraLg)
}

/// The one primary button of a dialog that [`submits`].
pub struct SubmitFooter {
    pub testid: SharedString,
    pub label: SharedString,
    pub tone: Tone,
    pub ready: bool,
    pub pending: bool,
}

impl SubmitFooter {
    /// With the chord drawn on the button.
    pub fn on<V: 'static>(
        self,
        surface: Dialog,
        submit: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
        cx: &Context<V>,
    ) -> Dialog {
        let button = self
            .button(submit, cx)
            .shortcut(chord(ShortcutId::FormSubmit, cx));
        surface.footer(button)
    }

    fn button<V: 'static>(
        self,
        submit: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
        cx: &Context<V>,
    ) -> ActionButton {
        let view = cx.weak_entity();
        primary_button(self.testid, self.label, self.tone)
            .disabled(!self.ready)
            .pending(self.pending)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| submit(view, window, cx)).ok();
            })
    }
}

/// [`SubmitFooter`] without the chord drawn, for a dialog whose web counterpart shows none.
pub fn submit_footer_without_chip<V: 'static>(
    surface: Dialog,
    (testid, label, tone): (impl Into<SharedString>, String, Tone),
    ready: bool,
    pending: bool,
    submit: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &Context<V>,
) -> Dialog {
    let footer = SubmitFooter {
        testid: testid.into(),
        label: label.into(),
        tone,
        ready,
        pending,
    };
    surface.footer(footer.button(submit, cx))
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
                footer_button(
                    self.discard_testid,
                    t(cx, common::ACTION_DISCARD_LABEL, &[]),
                    ButtonVariant::Dialog,
                )
                .disabled(!self.dirty)
                .on_press(move |window, cx| {
                    on_discard
                        .update(cx, |view, cx| discard(view, window, cx))
                        .ok();
                }),
            )
            .footer(
                primary_button(
                    self.save_testid,
                    t(cx, common::ACTION_SAVE_LABEL, &[]),
                    Tone::Primary,
                )
                .disabled(!self.can_save)
                .pending(self.saving)
                .shortcut(chord(ShortcutId::FormSubmit, cx))
                .on_press(move |_, cx| {
                    on_save.update(cx, save).ok();
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, TestAppContext};
    use gpui_component::input::{Input, InputState};
    use gpui_component::select::{Select, SelectState};

    use super::*;
    use crate::clock::Clock;

    struct Form {
        input: Entity<InputState>,
        submitted: usize,
    }

    impl Render for Form {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let surface = framed("form", "Form", cx)
                .initial_focus(&gpui::Focusable::focus_handle(self.input.read(cx), cx))
                .body(Input::new(&self.input));
            submits(surface, |this: &mut Self, _, _| this.submitted += 1, cx)
        }
    }

    /// The text field takes Mod+Enter as its own action, so the dialog must catch it there too.
    #[gpui::test]
    fn mod_enter_submits_from_a_text_field_once_until_released(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            gpui_component::init(cx);
            Clock::install_fixed(0, cx);
        });
        let (form, cx) = cx.add_window_view(|window, cx| Form {
            input: cx.new(|cx| InputState::new(window, cx)),
            submitted: 0,
        });
        cx.run_until_parked();
        let keys = if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        };
        let chord = Keystroke::parse(keys).unwrap();

        cx.simulate_event(KeyDownEvent {
            keystroke: chord.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyDownEvent {
            keystroke: chord.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        assert_eq!(form.read_with(cx, |f, _| f.submitted), 1);

        cx.simulate_event(KeyUpEvent { keystroke: chord });
        cx.simulate_keystrokes(keys);
        assert_eq!(form.read_with(cx, |f, _| f.submitted), 2);
    }

    struct Picker {
        select: Entity<SelectState<Vec<SharedString>>>,
        submitted: usize,
    }

    impl Render for Picker {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let surface = framed("picker", "Picker", cx)
                .initial_focus(&gpui::Focusable::focus_handle(self.select.read(cx), cx))
                .body(Select::new(&self.select));
            submits(surface, |this: &mut Self, _, _| this.submitted += 1, cx)
        }
    }

    /// A select binds the chord to its secondary confirm, which runs before any key listener.
    #[gpui::test]
    fn mod_enter_submits_from_a_select(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            gpui_component::init(cx);
            Clock::install_fixed(0, cx);
        });
        let (picker, cx) = cx.add_window_view(|window, cx| Picker {
            select: cx.new(|cx| SelectState::new(vec!["a".into()], None, window, cx)),
            submitted: 0,
        });
        cx.run_until_parked();
        let keys = if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        };

        cx.simulate_keystrokes(keys);
        assert_eq!(picker.read_with(cx, |p, _| p.submitted), 1);
    }
}
