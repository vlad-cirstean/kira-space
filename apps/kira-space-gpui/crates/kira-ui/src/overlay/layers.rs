//! The stack of open overlay layers and the focus each one returns to.
//!
//! One `LayerStack` per window, shared by every host and every floating widget. Escape pops the
//! top layer only; closing a lower layer leaves the ones above open. Each layer remembers the
//! element focused when it opened and gives it back on close.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::overlay::tooltip::QuietFocus;
use gpui::{App, AppContext as _, Entity, FocusHandle, Global, WeakEntity, Window, WindowId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LayerId(u64);

/// The element to refocus when a layer closes.
#[derive(Clone, Default)]
pub struct FocusReturn(Option<FocusHandle>);

impl FocusReturn {
    /// Remembers what has the focus now.
    pub fn capture(window: &Window, cx: &App) -> Self {
        Self(window.focused(cx))
    }

    /// Focuses the remembered element if it is still drawn, else runs `fallback`.
    pub fn restore(
        self,
        window: &mut Window,
        cx: &mut App,
        fallback: impl FnOnce(&mut Window, &mut App),
    ) {
        match self.0.filter(|handle| handle.is_rendered(window)) {
            Some(handle) => {
                // Focus handed back after a pointer's work shows no card, as on the web.
                if !window.last_input_was_keyboard() {
                    cx.set_global(QuietFocus(Some(handle.clone())));
                }
                window.focus(&handle, cx);
            }
            None => fallback(window, cx),
        }
    }
}

struct Layer {
    id: LayerId,
    opener: FocusReturn,
    /// A widget with no host put it here itself.
    own: bool,
    /// It took no focus: a list under the field being typed in.
    passive: bool,
}

#[derive(Default)]
pub struct Layers {
    next: u64,
    stack: Vec<Layer>,
    /// The dialogs drawn now, by their place in the order of opening.
    dialogs: Vec<u64>,
}

impl Layers {
    /// Opens a layer on top and remembers the focused element.
    pub fn push(&mut self, window: &Window, cx: &App) -> LayerId {
        self.add(FocusReturn::capture(window, cx), false, false)
    }

    fn add(&mut self, opener: FocusReturn, own: bool, passive: bool) -> LayerId {
        self.next += 1;
        let id = LayerId(self.next);
        self.stack.push(Layer {
            id,
            opener,
            own,
            passive,
        });
        id
    }

    /// The order so far, to hand to [`Self::has_own_since`] and [`Self::dialog_since`].
    fn mark(&self) -> u64 {
        self.next
    }

    fn add_dialog(&mut self) -> u64 {
        self.next += 1;
        self.dialogs.push(self.next);
        self.next
    }

    fn remove_dialog(&mut self, at: u64) {
        self.dialogs.retain(|dialog| *dialog != at);
    }

    /// Whether a dialog first drawn after `mark` is still drawn.
    fn dialog_since(&self, mark: u64) -> bool {
        self.dialogs.iter().any(|dialog| *dialog > mark)
    }

    /// Whether a widget's own layer opened after `mark` is still open.
    fn has_own_since(&self, mark: u64) -> bool {
        self.stack
            .iter()
            .any(|layer| layer.own && layer.id.0 > mark)
    }

    pub fn top(&self) -> Option<LayerId> {
        self.stack.last().map(|layer| layer.id)
    }

    pub fn is_top(&self, id: LayerId) -> bool {
        self.top() == Some(id)
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn contains(&self, id: LayerId) -> bool {
        self.stack.iter().any(|layer| layer.id == id)
    }

    /// Closes `id` alone and returns the focus to go back to. Under an open layer focus stays put:
    /// the layer above takes over where `id` came from, since its own opener left with `id`.
    pub fn close(&mut self, id: LayerId) -> Option<FocusReturn> {
        let at = self.stack.iter().position(|layer| layer.id == id)?;
        let closed = self.stack.remove(at);
        match self.stack.get_mut(at) {
            Some(above) => {
                above.opener = closed.opener;
                Some(FocusReturn::default())
            }
            None => Some(closed.opener),
        }
    }

    /// Escape: closes the top layer only.
    pub fn escape(&mut self) -> Option<(LayerId, FocusReturn)> {
        let layer = self.stack.pop()?;
        Some((layer.id, layer.opener))
    }
}

/// The open layers of a window, bottom first.
#[derive(Default)]
pub struct LayerStack {
    layers: Layers,
}

#[derive(Default)]
struct Stacks(RefCell<HashMap<WindowId, WeakEntity<LayerStack>>>);

impl Global for Stacks {}

impl LayerStack {
    /// A stack of no window: a test.
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self::default())
    }

    /// Makes [`Self::bind`] possible. Once, at start.
    pub fn install(cx: &mut App) {
        cx.default_global::<Stacks>();
    }

    /// Makes `stack` the one of `window`, so its hosts and its widgets share it. Their hold
    /// keeps it: a window with none left starts a new one.
    pub fn bind(window: WindowId, stack: &Entity<Self>, cx: &App) {
        if let Some(stacks) = cx.try_global::<Stacks>() {
            stacks.0.borrow_mut().insert(window, stack.downgrade());
        }
    }

    pub fn unbind(window: WindowId, cx: &App) {
        if let Some(stacks) = cx.try_global::<Stacks>() {
            stacks.0.borrow_mut().remove(&window);
        }
    }

    /// The stack of `window`, made at the first ask.
    pub fn of(window: &Window, cx: &mut App) -> Entity<Self> {
        let id = window.window_handle().window_id();
        let held = cx.default_global::<Stacks>().0.borrow().get(&id).cloned();
        let held = held.and_then(|stack| stack.upgrade());
        held.unwrap_or_else(|| {
            let stack = Self::new(cx);
            Self::bind(id, &stack, cx);
            stack
        })
    }

    /// Opens a host's layer on top and remembers the focused element.
    pub fn push(&mut self, window: &Window, cx: &App) -> LayerId {
        self.layers.push(window, cx)
    }

    /// Opens a widget's own layer on top; `opener` is what was focused when it was first drawn.
    pub(crate) fn push_own(&mut self, opener: FocusReturn, takes_focus: bool) -> LayerId {
        self.layers.add(opener, true, !takes_focus)
    }

    /// Whether a layer is over the page's keys: one that takes the focus.
    pub fn covers_page(&self) -> bool {
        self.layers.stack.iter().any(|layer| !layer.passive)
    }

    pub fn close(&mut self, id: LayerId) -> Option<FocusReturn> {
        self.layers.close(id)
    }

    pub fn contains(&self, id: LayerId) -> bool {
        self.layers.contains(id)
    }

    pub fn is_top(&self, id: LayerId) -> bool {
        self.layers.is_top(id)
    }

    pub(crate) fn mark(&self) -> u64 {
        self.layers.mark()
    }

    pub(crate) fn has_own_since(&self, mark: u64) -> bool {
        self.layers.has_own_since(mark)
    }

    pub(crate) fn add_dialog(&mut self) -> u64 {
        self.layers.add_dialog()
    }

    pub(crate) fn remove_dialog(&mut self, at: u64) {
        self.layers.remove_dialog(at);
    }

    pub(crate) fn dialog_since(&self, mark: u64) -> bool {
        self.layers.dialog_since(mark)
    }

    pub fn len(&self) -> usize {
        self.layers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

#[cfg(test)]
#[path = "layers_fixture.rs"]
mod fixture;

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::fixture::focus_window;
    use super::*;

    #[gpui::test]
    fn escape_closes_top_and_returns_focus(cx: &mut TestAppContext) {
        let (mut cx, [row, button, other]) = focus_window(cx);
        let mut layers = Layers::default();
        cx.update(|window, cx| window.focus(&row, cx));
        let dialog = cx.update(|window, cx| layers.push(window, cx));
        cx.update(|window, cx| window.focus(&button, cx));
        let confirm = cx.update(|window, cx| layers.push(window, cx));
        cx.update(|window, cx| window.focus(&other, cx));
        assert!(layers.is_top(confirm) && !layers.is_top(dialog));

        let (id, back) = layers.escape().unwrap();
        assert_eq!(id, confirm);
        cx.update(|window, cx| back.restore(window, cx, |_, _| panic!("opener is set")));
        cx.update(|window, _| assert!(button.is_focused(window)));
        assert_eq!(layers.top(), Some(dialog));

        let (_, back) = layers.escape().unwrap();
        cx.update(|window, cx| back.restore(window, cx, |_, _| panic!("opener is set")));
        cx.update(|window, _| assert!(row.is_focused(window)));
        assert!(layers.escape().is_none());
    }

    #[gpui::test]
    fn closing_a_lower_layer_keeps_the_upper_one_and_hands_it_the_opener(cx: &mut TestAppContext) {
        let (mut cx, [row, button, _]) = focus_window(cx);
        let mut layers = Layers::default();
        cx.update(|window, cx| window.focus(&row, cx));
        let bottom = cx.update(|window, cx| layers.push(window, cx));
        cx.update(|window, cx| window.focus(&button, cx));
        let top = cx.update(|window, cx| layers.push(window, cx));
        let back = layers.close(bottom).unwrap();
        cx.update(|window, cx| back.restore(window, cx, |_, _| {}));
        cx.update(|window, _| assert!(button.is_focused(window), "focus stays put"));
        assert!(layers.is_top(top) && !layers.contains(bottom));
        assert!(layers.close(bottom).is_none());
        let back = layers.close(top).unwrap();
        cx.update(|window, cx| back.restore(window, cx, |_, _| panic!("opener is set")));
        cx.update(|window, _| assert!(row.is_focused(window)));
    }

    #[gpui::test]
    fn nothing_focused_runs_the_fallback(cx: &mut TestAppContext) {
        let (mut cx, _) = focus_window(cx);
        let mut layers = Layers::default();
        cx.update(|window, cx| layers.push(window, cx));
        let (_, back) = layers.escape().unwrap();
        let ran = std::cell::Cell::new(false);
        cx.update(|window, cx| back.restore(window, cx, |_, _| ran.set(true)));
        assert!(ran.get());
    }
}
