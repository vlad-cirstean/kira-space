//! What every searchable side panel answers: Mod+F and the menu's Find while it holds the focus,
//! and typing over it.

use gpui::{Context, Div, InteractiveElement as _, KeyDownEvent, Window, actions};

use crate::shortcuts::{Scope, Shortcut, ShortcutId};

actions!(
    kira,
    [
        /// The menu's Find, served by the panel holding the focus.
        FindInPanel
    ]
);

pub trait PanelSearch: Sized + 'static {
    /// Shows the field, focuses it and selects its text.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>);

    /// A character typed on the panel outside the field goes into it.
    fn type_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>);

    fn search_focused(&self, window: &Window, cx: &Context<Self>) -> bool;
}

/// Makes `root` the panel's search scope.
pub fn panel_search<V: PanelSearch>(root: Div, cx: &mut Context<V>) -> Div {
    root.key_context(Scope::Panel.key_context().unwrap_or_default())
        .on_action(cx.listener(|view, _: &FindInPanel, window, cx| view.open_search(window, cx)))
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
            if let Some(text) = typed.filter(|_| !held && !view.search_focused(window, cx)) {
                view.type_search(text, window, cx);
                cx.stop_propagation();
            }
        }))
}
