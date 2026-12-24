//! What every searchable side panel answers: Mod+F and the menu's Find while it holds the focus,
//! and typing over it.

use gpui::{Context, Div, Entity, InteractiveElement as _, KeyDownEvent, Window, actions};
use gpui_component::input::{InputState, SelectAll};

use crate::shortcuts::{Scope, Shortcut, ShortcutId};

actions!(
    kira,
    [
        /// The menu's Find, served by the panel holding the focus.
        FindInPanel
    ]
);

pub trait PanelSearch: Sized + 'static {
    fn search_input(&self) -> &Entity<InputState>;

    /// Shows the field; `false` when the panel has nothing to search.
    fn show_field(&mut self, cx: &mut Context<Self>) -> bool;

    /// The field's value was set by typing on the panel.
    fn typed(&mut self, _value: &str, _cx: &mut Context<Self>) {}

    /// Shows the field, focuses it and selects its text.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.show_field(cx) {
            return false;
        }
        let input = self.search_input().clone();
        input.update(cx, |input, cx| input.focus(window, cx));
        window.defer(cx, |window, cx| {
            window.dispatch_action(Box::new(SelectAll), cx);
        });
        cx.notify();
        true
    }

    /// A character typed on the panel outside the field goes into it.
    fn type_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_search(window, cx) {
            let input = self.search_input().clone();
            let value = format!("{}{text}", input.read(cx).value());
            input.update(cx, |input, cx| input.set_value(&value, window, cx));
            self.typed(&value, cx);
        }
    }
}

/// Whether the focus is inside a text input, whose keys are its own.
pub fn text_input_focused(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"))
}

/// Makes `root` the panel's search scope.
pub fn panel_search<V: PanelSearch>(root: Div, cx: &mut Context<V>) -> Div {
    root.key_context(Scope::Panel.key_context().unwrap_or_default())
        .on_action(cx.listener(|view, _: &FindInPanel, window, cx| {
            view.open_search(window, cx);
        }))
        .on_action(cx.listener(|view, chord: &Shortcut, window, cx| {
            if chord.id == ShortcutId::PanelFind {
                view.open_search(window, cx);
            } else {
                cx.propagate();
            }
        }))
        .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
            let keys = &event.keystroke;
            let held = keys.modifiers.control || keys.modifiers.platform || keys.modifiers.alt;
            let typed = keys.key_char.as_deref().filter(|text| {
                text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && c != ' ')
            });
            if let Some(text) = typed.filter(|_| !held && !text_input_focused(window)) {
                view.type_search(text, window, cx);
                cx.stop_propagation();
            }
        }))
}
