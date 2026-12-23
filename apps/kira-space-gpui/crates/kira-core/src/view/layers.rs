//! One stack of overlay layers per window, shared by every host. Escape closes the top layer
//! only, and closing a layer gives focus back to the element that opened it.

use gpui::{App, AppContext as _, Context, Entity, Window};
use kira_ui::overlay::{LayerId, Layers};

/// The open layers of a window, bottom first.
#[derive(Default)]
pub struct LayerStack {
    layers: Layers,
}

impl LayerStack {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self::default())
    }

    pub fn is_top(&self, id: LayerId) -> bool {
        self.layers.is_top(id)
    }

    pub fn len(&self) -> usize {
        self.layers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

/// A host's hold on its layer: open while the host's thing is shown.
#[derive(Default)]
pub struct LayerSlot {
    id: Option<LayerId>,
}

impl LayerSlot {
    /// Pushes a layer when `shown` turned true and closes it when it turned false. Call on every
    /// change of the host's state. Focus goes back one frame later, after the layer's elements are
    /// gone.
    pub fn sync(
        &mut self,
        shown: bool,
        stack: &Entity<LayerStack>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let held = self.id.filter(|id| stack.read(cx).layers.contains(*id));
        match (shown, held) {
            (true, None) => {
                self.id = Some(stack.update(cx, |stack, cx| {
                    let id = stack.layers.push(window, cx);
                    cx.notify();
                    id
                }));
            }
            (false, Some(id)) => {
                self.id = None;
                let back = stack.update(cx, |stack, cx| {
                    let back = stack.layers.close(id);
                    cx.notify();
                    back
                });
                if let Some(back) = back {
                    window.defer(cx, move |window, cx| {
                        back.restore(window, cx, |_, _| {});
                    });
                }
            }
            (false, None) => self.id = None,
            (true, Some(_)) => {}
        }
    }

    /// Whether the host's layer is the top one: the flag every widget takes as `top`.
    pub fn is_top(&self, stack: &Entity<LayerStack>, cx: &App) -> bool {
        self.id.is_some_and(|id| stack.read(cx).is_top(id))
    }
}

/// Re-renders `host` whenever the stack changes, since a host's `top` flag depends on it.
pub fn follow<T: 'static>(stack: &Entity<LayerStack>, cx: &mut Context<T>) -> gpui::Subscription {
    cx.observe(stack, |_, _, cx| cx.notify())
}

#[cfg(test)]
mod tests {
    use gpui::{
        FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
        TestAppContext, VisualTestContext, div,
    };

    use super::*;

    struct Drawn([FocusHandle; 3]);

    impl Render for Drawn {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.0.iter().map(|handle| div().track_focus(handle)))
        }
    }

    fn window(cx: &mut TestAppContext) -> (VisualTestContext, [FocusHandle; 3]) {
        let handles: [FocusHandle; 3] = cx.update(|cx| std::array::from_fn(|_| cx.focus_handle()));
        let drawn = handles.clone();
        let window = cx.add_window(|_, _| Drawn(drawn));
        cx.run_until_parked();
        (VisualTestContext::from_window(window.into(), cx), handles)
    }

    #[gpui::test]
    fn the_last_layer_to_open_is_the_only_top_and_closing_it_returns_focus(
        cx: &mut TestAppContext,
    ) {
        let (mut cx, [row, button, other]) = window(cx);
        let stack = cx.update(|_, cx| LayerStack::new(cx));
        let (mut menu, mut confirm) = (LayerSlot::default(), LayerSlot::default());
        cx.update(|window, cx| window.focus(&row, cx));
        cx.update(|window, cx| menu.sync(true, &stack, window, cx));
        cx.update(|window, cx| window.focus(&button, cx));
        cx.update(|window, cx| confirm.sync(true, &stack, window, cx));
        cx.update(|window, cx| window.focus(&other, cx));
        cx.update(|_, cx| {
            assert!(confirm.is_top(&stack, cx) && !menu.is_top(&stack, cx));
        });

        cx.update(|window, cx| confirm.sync(false, &stack, window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(button.is_focused(window), "focus returns to the opener");
            assert!(menu.is_top(&stack, cx));
        });
        cx.update(|window, cx| menu.sync(false, &stack, window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(row.is_focused(window));
            assert!(stack.read(cx).is_empty());
        });
    }

    #[gpui::test]
    fn closing_a_lower_layer_leaves_the_upper_one_top(cx: &mut TestAppContext) {
        let (mut cx, _) = window(cx);
        let stack = cx.update(|_, cx| LayerStack::new(cx));
        let (mut low, mut high) = (LayerSlot::default(), LayerSlot::default());
        cx.update(|window, cx| {
            low.sync(true, &stack, window, cx);
            high.sync(true, &stack, window, cx);
            low.sync(false, &stack, window, cx);
        });
        cx.update(|window, cx| {
            assert_eq!(stack.read(cx).len(), 1);
            assert!(high.is_top(&stack, cx));
            high.sync(false, &stack, window, cx);
            assert!(stack.read(cx).is_empty());
        });
    }
}
