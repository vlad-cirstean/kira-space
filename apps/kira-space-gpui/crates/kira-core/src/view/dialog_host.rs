//! A window's holder of one dialog that has its own model: it makes the model on open, drops it on
//! close and keeps the dialog's place in the overlay stack. A slice's window host.

use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Div, Empty, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, Modifiers, ParentElement as _, Render, RenderOnce, SharedString,
    Styled as _, Subscription, WeakEntity, Window, div,
};
use gpui_component::dialog::Confirm;
use gpui_component::input::Enter;

use super::confirm::ask_discard;
use super::layers::{HostLayers, LayerSlot};
use crate::dialogs::confirm::Tone;
use crate::shortcuts::{ShortcutId, chord};
use crate::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::Space;
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_ui::overlay::chord_latch::{take_action, take_key};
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
        self.show(view, window, cx);
    }

    /// Shows a dialog whose model lives on its own, over any it holds.
    pub fn show(&mut self, view: Entity<V>, window: &mut Window, cx: &mut Context<Self>) {
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        self.open = Some((view, subscription));
        self.layer(true, window, cx);
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = None;
        self.layer(false, window, cx);
    }

    /// The dialog shown, if any.
    pub fn view(&self) -> Option<&Entity<V>> {
        self.open.as_ref().map(|(view, _)| view)
    }

    /// `None` while nothing is shown, else whether the dialog is the top layer.
    pub fn on_top(&self, cx: &App) -> Option<bool> {
        self.open
            .as_ref()
            .map(|_| self.layers.is_top(&self.slot, cx))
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

/// A host that shows the dialog `wanted` names in `model`, made anew when that key changes and
/// dropped when it names none. `build` is handed the model: one that captured it would keep it
/// alive from its own subscription.
pub fn follow_host<V: DialogView, M: 'static, K: Clone + PartialEq + 'static>(
    model: &Entity<M>,
    wanted: impl Fn(&M) -> Option<K> + 'static,
    build: impl Fn(K, Entity<M>, &mut Window, &mut Context<V>) -> V + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<DialogHost<V>> {
    cx.new(|cx| {
        let mut shown = None;
        cx.observe_in(
            model,
            window,
            move |host: &mut DialogHost<V>, model, window, cx| {
                let next = wanted(model.read(cx));
                if next == shown {
                    return;
                }
                shown.clone_from(&next);
                match next {
                    Some(key) => {
                        host.open(|_, window, cx| build(key, model, window, cx), window, cx);
                    }
                    None => host.close(window, cx),
                }
            },
        )
        .detach();
        DialogHost::new(window, cx)
    })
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

/// A dialog that Mod+Enter submits, whatever holds the focus. A held chord submits once. Below the
/// top layer it lets the chord through to the dialog above, which is its child in dispatch order.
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
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let save_chord = self.save_chord;
        let top = self.surface.on_top();
        let (on_key, on_enter, on_confirm) =
            (self.submit.clone(), self.submit.clone(), self.submit);
        div()
            .absolute()
            .inset_0()
            // Before the focused element, so a button or a field does not take the chord first.
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if !top
                    || key.modifiers != Modifiers::secondary_key(cx)
                    || !(key.key == "enter" || save_chord && key.key == "s")
                {
                    return;
                }
                cx.stop_propagation();
                if take_key(event.is_held, cx) {
                    on_key(window, cx);
                }
            })
            // A text field and a select bind the chord to their own action, which runs before any
            // key listener.
            .capture_action(move |enter: &Enter, window, cx| {
                if top && enter.secondary {
                    submit_action(&on_enter, window, cx);
                }
            })
            .capture_action(move |confirm: &Confirm, window, cx| {
                if top && confirm.secondary {
                    submit_action(&on_confirm, window, cx);
                }
            })
            .child(self.surface)
    }
}

/// Submits for an action that carries the chord.
fn submit_action(submit: &Submit, window: &mut Window, cx: &mut App) {
    cx.stop_propagation();
    if take_action(cx) {
        submit(window, cx);
    }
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

/// Cancel and the action of a popover form, at its end.
pub fn popover_footer(
    cancel_testid: impl Into<SharedString>,
    action: ActionButton,
    cancel: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let label = t(cx, common::ACTION_CANCEL_LABEL, &[]);
    kira_ui::row(Space::S2)
        .justify_end()
        .child(footer_button(cancel_testid, label, ButtonVariant::Dialog).on_press(cancel))
        .child(action)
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
    use gpui::{FocusHandle, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, px};
    use gpui_component::input::{Input, InputState};
    use gpui_component::select::{Select, SelectState};

    use super::*;
    use crate::clock::Clock;
    use crate::view::chord::chorded;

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

    /// A window as the app opens one, so a release is seen.
    fn rooted<V: Render>(
        cx: &mut TestAppContext,
        build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
    ) -> (Entity<V>, &mut VisualTestContext) {
        let mut built = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| build(window, cx));
            built = Some(view.clone());
            kira_ui::theme::window_root(view, window, cx)
        });
        cx.run_until_parked();
        (built.expect("the window built its view"), cx)
    }

    fn setup(cx: &mut TestAppContext) -> &'static str {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            gpui_component::init(cx);
            Clock::install_fixed(0, cx);
        });
        if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    }

    /// A dialog opened inside another, as a secret's value dialog is.
    struct Nested {
        input: Entity<InputState>,
        outer: usize,
        inner: usize,
    }

    impl Render for Nested {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let inner = framed("inner", "Inner", cx)
                .initial_focus(&gpui::Focusable::focus_handle(self.input.read(cx), cx))
                .body(Input::new(&self.input));
            let inner = submits(inner, |this: &mut Self, _, _| this.inner += 1, cx);
            let outer = framed("outer", "Outer", cx).top(false).body(inner);
            submits(outer, |this: &mut Self, _, _| this.outer += 1, cx).or_save_chord()
        }
    }

    #[gpui::test]
    fn mod_enter_in_a_nested_dialog_submits_the_top_one_alone(cx: &mut TestAppContext) {
        let keys = setup(cx);
        let (nested, cx) = rooted(cx, |window, cx| Nested {
            input: cx.new(|cx| InputState::new(window, cx)),
            outer: 0,
            inner: 0,
        });
        cx.simulate_keystrokes(keys);
        assert_eq!(nested.read_with(cx, |n, _| (n.outer, n.inner)), (0, 1));
    }

    /// A submit puts a prompt in the dialog's place; the held chord must not answer it.
    struct Handover {
        input: Entity<InputState>,
        submitted: bool,
        answered: usize,
        focus: FocusHandle,
    }

    impl Render for Handover {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if self.submitted {
                self.focus.focus(window, cx);
                let view = cx.weak_entity();
                let prompt = div().size(px(10.)).track_focus(&self.focus);
                return chorded(prompt, move |_, _, cx| {
                    view.update(cx, |this, _| this.answered += 1).ok();
                })
                .into_any_element();
            }
            let surface = framed("form", "Form", cx)
                .initial_focus(&gpui::Focusable::focus_handle(self.input.read(cx), cx))
                .body(Input::new(&self.input));
            let submit = |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                this.submitted = true;
                cx.notify();
            };
            submits(surface, submit, cx).into_any_element()
        }
    }

    #[gpui::test]
    fn a_held_chord_that_submits_does_not_answer_the_prompt_behind(cx: &mut TestAppContext) {
        let keys = setup(cx);
        let (view, cx) = rooted(cx, |window, cx| Handover {
            input: cx.new(|cx| InputState::new(window, cx)),
            submitted: false,
            answered: 0,
            focus: cx.focus_handle(),
        });
        let press = KeyDownEvent {
            keystroke: Keystroke::parse(keys).unwrap(),
            is_held: false,
            prefer_character_input: false,
        };

        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.submitted));
        // X11: the repeat is a new press with no release before it.
        cx.simulate_event(press.clone());
        assert_eq!(view.read_with(cx, |v, _| v.answered), 0);

        cx.simulate_event(KeyUpEvent {
            keystroke: press.keystroke.clone(),
        });
        cx.simulate_event(press);
        assert_eq!(view.read_with(cx, |v, _| v.answered), 1);
    }

    /// The text field takes Mod+Enter as its own action, so the dialog must catch it there too.
    #[gpui::test]
    fn mod_enter_submits_from_a_text_field_once_until_released(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            gpui_component::init(cx);
            Clock::install_fixed(0, cx);
        });
        let (form, cx) = rooted(cx, |window, cx| Form {
            input: cx.new(|cx| InputState::new(window, cx)),
            submitted: 0,
        });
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
