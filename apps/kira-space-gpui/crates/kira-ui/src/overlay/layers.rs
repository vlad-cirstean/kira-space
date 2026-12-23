//! The stack of open overlay layers and the focus each one returns to.
//!
//! A host keeps one `Layers` per window. Escape pops the top layer only; closing a lower layer
//! leaves the ones above open. Each layer remembers the element focused when it opened and gives it
//! back on close.

use gpui::{App, FocusHandle, Window};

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
            Some(handle) => window.focus(&handle, cx),
            None => fallback(window, cx),
        }
    }
}

struct Layer {
    id: LayerId,
    opener: FocusReturn,
}

#[derive(Default)]
pub struct Layers {
    next: u64,
    stack: Vec<Layer>,
}

impl Layers {
    /// Opens a layer on top and remembers the focused element.
    pub fn push(&mut self, window: &Window, cx: &App) -> LayerId {
        self.next += 1;
        let id = LayerId(self.next);
        self.stack.push(Layer {
            id,
            opener: FocusReturn::capture(window, cx),
        });
        id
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

#[cfg(test)]
mod tests {
    use gpui::{
        Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, TestAppContext,
        VisualTestContext, div,
    };

    use super::*;

    struct Drawn([FocusHandle; 3]);

    impl Render for Drawn {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.0.iter().map(|handle| div().track_focus(handle)))
        }
    }

    fn open(cx: &mut TestAppContext) -> (VisualTestContext, [FocusHandle; 3]) {
        let handles: [FocusHandle; 3] = cx.update(|cx| std::array::from_fn(|_| cx.focus_handle()));
        let drawn = handles.clone();
        let window = cx.add_window(|_, _| Drawn(drawn));
        cx.run_until_parked();
        (VisualTestContext::from_window(window.into(), cx), handles)
    }

    #[gpui::test]
    fn escape_closes_top_and_returns_focus(cx: &mut TestAppContext) {
        let (mut cx, [row, button, other]) = open(cx);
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
        let (mut cx, [row, button, _]) = open(cx);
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
        let (mut cx, _) = open(cx);
        let mut layers = Layers::default();
        cx.update(|window, cx| layers.push(window, cx));
        let (_, back) = layers.escape().unwrap();
        let ran = std::cell::Cell::new(false);
        cx.update(|window, cx| back.restore(window, cx, |_, _| ran.set(true)));
        assert!(ran.get());
    }
}
