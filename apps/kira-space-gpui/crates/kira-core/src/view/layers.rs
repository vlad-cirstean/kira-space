//! One stack of overlay layers per window, shared by every host. Escape closes the top layer
//! only, and closing a layer gives focus back to the element that opened it.

use super::overlays::OverlayRegistry;
use gpui::{App, AppContext as _, Context, Entity, Subscription, Window};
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

/// The window's stack as a dialog host holds it: it re-renders with the stack, so each slot's
/// `top` stays current.
#[derive(Default)]
pub struct HostLayers {
    stack: Option<Entity<LayerStack>>,
    _follow: Option<Subscription>,
}

impl HostLayers {
    pub fn of<T: 'static>(window: &Window, cx: &mut Context<T>) -> Self {
        let stack = OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.layers);
        Self {
            _follow: stack.as_ref().map(|stack| follow(stack, cx)),
            stack,
        }
    }

    pub fn sync(&self, slot: &mut LayerSlot, shown: bool, window: &mut Window, cx: &mut App) {
        if let Some(stack) = &self.stack {
            slot.sync(shown, stack, window, cx);
        }
    }

    /// With no stack there is nothing above, so the slot is top.
    pub fn is_top(&self, slot: &LayerSlot, cx: &App) -> bool {
        self.stack
            .as_ref()
            .is_none_or(|stack| slot.is_top(stack, cx))
    }
}

/// A model its host shows while it is open.
pub trait Opens: 'static {
    fn is_open(&self) -> bool;
}

/// The view of one model in a window. Its layer follows the model's open state, and it re-renders
/// when the model or the stack changes.
pub struct LayerHost<M> {
    pub(super) model: Entity<M>,
    pub(super) layers: Entity<LayerStack>,
    pub(super) slot: LayerSlot,
    _subscriptions: Vec<Subscription>,
}

impl<M: Opens> LayerHost<M> {
    pub fn new(
        model: Entity<M>,
        layers: Entity<LayerStack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_in(&model, window, |host, model, window, cx| {
                let open = model.read(cx).is_open();
                host.slot.sync(open, &host.layers, window, cx);
                cx.notify();
            }),
            follow(&layers, cx),
        ];
        Self {
            model,
            layers,
            slot: LayerSlot::default(),
            _subscriptions: subscriptions,
        }
    }
}

/// Re-renders `host` whenever the stack changes, since a host's `top` flag depends on it.
pub fn follow<T: 'static>(stack: &Entity<LayerStack>, cx: &mut Context<T>) -> Subscription {
    cx.observe(stack, |_, _, cx| cx.notify())
}

#[cfg(test)]
#[path = "../../../kira-ui/src/overlay/layers_fixture.rs"]
mod fixture;

#[cfg(test)]
mod tests {
    use super::fixture::focus_window;
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn the_last_layer_to_open_is_the_only_top_and_closing_it_returns_focus(
        cx: &mut TestAppContext,
    ) {
        let (mut cx, [row, button, other]) = focus_window(cx);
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
        let (mut cx, _) = focus_window(cx);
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
