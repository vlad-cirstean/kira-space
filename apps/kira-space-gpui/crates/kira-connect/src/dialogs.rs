//! Which connection dialog of a window is open, and the view that shows it. New connection hands
//! over to the file dialog once the file exists.

use std::collections::HashMap;

use gpui::{
    App, AppContext as _, Context, Empty, Entity, Global, IntoElement, Render, Subscription, Window,
};
use kira_core::view::layers::{LayerSlot, LayerStack};
use kira_core::view::overlays::OverlayRegistry;

use crate::file_dialog::FileDialog;
use crate::new_dialog::NewDialog;

/// A dialog view that answers Escape only while it is the top layer.
pub(crate) trait Layered: Sized + 'static {
    fn top(&mut self) -> &mut bool;

    fn set_top(&mut self, top: bool, cx: &mut Context<Self>) {
        if std::mem::replace(self.top(), top) != top {
            cx.notify();
        }
    }
}

#[derive(Default)]
struct Windows(HashMap<String, Entity<Dialogs>>);

impl Global for Windows {}

#[derive(Default)]
pub(crate) struct Dialogs {
    new_open: bool,
    /// The connection file open in the file dialog.
    file: Option<String>,
}

impl Dialogs {
    pub(crate) fn of(window_key: &str, cx: &mut App) -> Entity<Self> {
        if let Some(held) = cx.try_global::<Windows>().and_then(|w| w.0.get(window_key)) {
            return held.clone();
        }
        let entity = cx.new(|_| Self::default());
        cx.default_global::<Windows>()
            .0
            .insert(window_key.to_owned(), entity.clone());
        entity
    }

    pub(crate) fn open_new(&mut self, cx: &mut Context<Self>) {
        self.new_open = true;
        cx.notify();
    }

    pub(crate) fn close_new(&mut self, cx: &mut Context<Self>) {
        self.new_open = false;
        cx.notify();
    }

    pub(crate) fn open_file(&mut self, file: &str, cx: &mut Context<Self>) {
        self.file = Some(file.to_owned());
        cx.notify();
    }

    pub(crate) fn close_file(&mut self, cx: &mut Context<Self>) {
        self.file = None;
        cx.notify();
    }
}

pub(crate) struct ConnectHost {
    dialogs: Entity<Dialogs>,
    new: Option<Entity<NewDialog>>,
    file: Option<(String, Entity<FileDialog>)>,
    new_layer: LayerSlot,
    file_layer: LayerSlot,
    layers: Option<Entity<LayerStack>>,
    _subscriptions: Vec<Subscription>,
}

impl ConnectHost {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let layers = OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.layers);
        let mut subscriptions = vec![cx.observe_in(&dialogs, window, Self::sync)];
        if let Some(layers) = &layers {
            subscriptions.push(kira_core::view::layers::follow(layers, cx));
        }
        Self {
            dialogs,
            new: None,
            file: None,
            new_layer: LayerSlot::default(),
            file_layer: LayerSlot::default(),
            layers,
            _subscriptions: subscriptions,
        }
    }

    fn sync(&mut self, dialogs: Entity<Dialogs>, window: &mut Window, cx: &mut Context<Self>) {
        let (new_open, file) = {
            let d = dialogs.read(cx);
            (d.new_open, d.file.clone())
        };
        match (new_open, self.new.is_some()) {
            (true, false) => {
                let dialogs = self.dialogs.clone();
                self.new = Some(cx.new(|cx| NewDialog::new(dialogs, window, cx)));
            }
            (false, true) => self.new = None,
            _ => {}
        }
        if self.file.as_ref().map(|(name, _)| name) != file.as_ref() {
            let dialogs = self.dialogs.clone();
            self.file = file.map(|name| {
                let view = cx.new(|cx| FileDialog::new(dialogs, name.clone(), cx));
                (name, view)
            });
        }
        if let Some(layers) = &self.layers {
            self.new_layer.sync(self.new.is_some(), layers, window, cx);
            self.file_layer
                .sync(self.file.is_some(), layers, window, cx);
        }
        cx.notify();
    }
}

impl Render for ConnectHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(layers) = &self.layers {
            let new_top = self.new_layer.is_top(layers, cx);
            let file_top = self.file_layer.is_top(layers, cx);
            if let Some(view) = &self.new {
                view.update(cx, |v, cx| v.set_top(new_top, cx));
            }
            if let Some((_, view)) = &self.file {
                view.update(cx, |v, cx| v.set_top(file_top, cx));
            }
        }
        // The dialog is the root: its absolute scrim would clip to nothing in a wrapping box.
        match (&self.new, &self.file) {
            (_, Some((_, view))) => view.clone().into_any_element(),
            (Some(view), None) => view.clone().into_any_element(),
            (None, None) => Empty.into_any_element(),
        }
    }
}
