//! A window's dialog of one kind, opened by setting its slot in [`Dialogs`].

use gpui::{
    AppContext as _, Context, Empty, Entity, IntoElement, Render, Subscription, WeakEntity, Window,
};
use kira_core::view::layers::{HostLayers, LayerSlot};

use super::dialogs::Dialogs;
use super::flow::Win;

pub(crate) trait DialogView: Render + Sized {
    type Key: Clone + PartialEq + 'static;

    fn wanted(dialogs: &Dialogs) -> Option<Self::Key>;
    fn clear(dialogs: &mut Dialogs);
    fn build(
        key: Self::Key,
        win: &Win,
        host: WeakEntity<Host<Self>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;
    /// Whether no other layer is above, so keys are the dialog's.
    fn set_top(&mut self, top: bool);
}

pub(crate) struct Host<V: DialogView> {
    win: Win,
    dialogs: Entity<Dialogs>,
    open: Option<(V::Key, Entity<V>, Subscription)>,
    slot: LayerSlot,
    layers: HostLayers,
    _watch: Subscription,
}

impl<V: DialogView> Host<V> {
    pub(crate) fn new(win: Win, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(&win.key, cx);
        let watch = cx.observe_in(&dialogs, window, Self::sync);
        Self {
            win,
            dialogs,
            open: None,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
            _watch: watch,
        }
    }

    fn sync(&mut self, dialogs: Entity<Dialogs>, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = V::wanted(dialogs.read(cx));
        if wanted.as_ref() == self.open.as_ref().map(|(key, _, _)| key) {
            return;
        }
        self.open = wanted.map(|key| {
            let host = cx.entity().downgrade();
            let view = cx.new(|cx| V::build(key.clone(), &self.win, host, window, cx));
            let subscription = cx.observe(&view, |_, _, cx| cx.notify());
            (key, view, subscription)
        });
        self.layers
            .sync(&mut self.slot, self.open.is_some(), window, cx);
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| {
            V::clear(d);
            cx.notify();
        });
    }
}

impl<V: DialogView> Render for Host<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((_, view, _)) = &self.open else {
            return Empty.into_any_element();
        };
        let top = self.layers.is_top(&self.slot, cx);
        view.update(cx, |view, _| view.set_top(top));
        view.clone().into_any_element()
    }
}
