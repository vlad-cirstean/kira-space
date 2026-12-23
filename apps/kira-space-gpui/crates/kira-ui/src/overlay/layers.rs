//! The stack of open overlay layers and the focus each one returns to.
//!
//! A host keeps one `Layers` per window. Escape pops the top layer only; closing a layer closes
//! the ones above it. Each layer remembers the element focused when it opened and gives it back on
//! close.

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

    /// Focuses the remembered element, else runs `fallback`.
    pub fn restore(
        self,
        window: &mut Window,
        cx: &mut App,
        fallback: impl FnOnce(&mut Window, &mut App),
    ) {
        match self.0 {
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

    /// Closes `id` and every layer above it. Returns the focus `id` came from.
    pub fn close(&mut self, id: LayerId) -> Option<FocusReturn> {
        let at = self.stack.iter().position(|layer| layer.id == id)?;
        let mut closed = self.stack.split_off(at);
        Some(closed.swap_remove(0).opener)
    }

    /// Escape: closes the top layer only.
    pub fn escape(&mut self) -> Option<(LayerId, FocusReturn)> {
        let layer = self.stack.pop()?;
        Some((layer.id, layer.opener))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{IntoElement, Render, TestAppContext, VisualTestContext, div};

    use super::*;

    struct Empty;

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn window(cx: &mut TestAppContext) -> (VisualTestContext, [FocusHandle; 3]) {
        let window = cx.add_window(|_, _| Empty);
        let handles = cx.update(|cx| [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()]);
        (VisualTestContext::from_window(window.into(), cx), handles)
    }

    #[gpui::test]
    fn escape_closes_top_and_returns_focus(cx: &mut TestAppContext) {
        let (mut cx, [row, button, other]) = window(cx);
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
    fn closing_a_layer_closes_those_above(cx: &mut TestAppContext) {
        let (mut cx, _) = window(cx);
        let mut layers = Layers::default();
        let bottom = cx.update(|window, cx| layers.push(window, cx));
        let _mid = cx.update(|window, cx| layers.push(window, cx));
        let _top = cx.update(|window, cx| layers.push(window, cx));
        assert!(layers.close(bottom).is_some());
        assert!(layers.is_empty());
        assert!(layers.close(bottom).is_none());
    }

    #[gpui::test]
    fn nothing_focused_runs_the_fallback(cx: &mut TestAppContext) {
        let (mut cx, _) = window(cx);
        let mut layers = Layers::default();
        cx.update(|window, cx| layers.push(window, cx));
        let (_, back) = layers.escape().unwrap();
        let ran = std::cell::Cell::new(false);
        cx.update(|window, cx| back.restore(window, cx, |_, _| ran.set(true)));
        assert!(ran.get());
    }
}
