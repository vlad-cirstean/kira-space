//! The overlay models of each open window, so a view reaches its window's menu, toasts and
//! confirm dialog, and the discard question reaches the window the user is in.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, AppContext as _, Entity, Global, Pixels, Point, Window, WindowId};

use super::corner::Corner;
use super::layers::LayerStack;
use super::palette::Palette;
use super::toasts::Toasts;
use crate::dialogs::confirm::ConfirmDialog;
use crate::dialogs::context_menu::{ContextMenu, MenuItem};
use crate::update::UpdateDialog;

/// One window's overlay models. Needs the `Persisted` global: the palette reads its recents.
#[derive(Clone)]
pub struct WindowOverlays {
    pub layers: Entity<LayerStack>,
    pub confirm: Entity<ConfirmDialog>,
    pub menu: Entity<ContextMenu>,
    pub toasts: Entity<Toasts>,
    pub corner: Entity<Corner>,
    pub palette: Entity<Palette>,
    pub update: Entity<UpdateDialog>,
}

impl WindowOverlays {
    pub fn new(cx: &mut App) -> Self {
        let update = super::update::shared(cx);
        Self {
            update: cx.new(|cx| UpdateDialog::new(update, cx)),
            layers: LayerStack::new(cx),
            confirm: cx.new(|_| ConfirmDialog::default()),
            menu: cx.new(|_| ContextMenu::default()),
            toasts: cx.new(|_| Toasts::default()),
            corner: cx.new(|_| Corner::default()),
            palette: cx.new(|cx| Palette::new(cx)),
        }
    }
}

pub(super) type Map = Rc<RefCell<BTreeMap<WindowId, WindowOverlays>>>;

/// The overlays of every open window, one registry per app.
#[derive(Default)]
pub struct OverlayRegistry(Map);

impl Global for OverlayRegistry {}

impl OverlayRegistry {
    /// Sets the registry and the discard question that reads it. Once, at start.
    pub fn install(cx: &mut App) {
        let registry = Self::default();
        LayerStack::install(cx);
        super::confirm::install_discard(registry.0.clone(), cx);
        cx.set_global(registry);
    }

    pub fn register(window: WindowId, overlays: WindowOverlays, cx: &App) {
        LayerStack::bind(window, &overlays.layers, cx);
        cx.global::<Self>().0.borrow_mut().insert(window, overlays);
    }

    pub fn unregister(window: WindowId, cx: &App) {
        LayerStack::unbind(window, cx);
        cx.global::<Self>().0.borrow_mut().remove(&window);
    }

    pub fn of(window: WindowId, cx: &App) -> Option<WindowOverlays> {
        cx.global::<Self>().0.borrow().get(&window).cloned()
    }
}

/// A window with its overlays registered, for a test that asks a question.
#[cfg(test)]
pub(crate) fn test_window(
    cx: &mut gpui::TestAppContext,
) -> (gpui::WindowHandle<gpui::Empty>, WindowOverlays) {
    cx.update(|cx| {
        OverlayRegistry::install(cx);
        cx.set_global(crate::persisted::Persisted(std::rc::Rc::new(
            crate::persisted::MemoryStorage::new(Default::default()),
        )));
    });
    let window = cx.add_window(|_, _| gpui::Empty);
    let overlays = cx.update(WindowOverlays::new);
    cx.update(|cx| OverlayRegistry::register(window.window_id(), overlays.clone(), cx));
    (window, overlays)
}

/// Opens the context menu of `window` at `at`; an empty menu does not open.
pub fn open_menu(window: &Window, at: Point<Pixels>, items: Vec<MenuItem>, cx: &mut App) {
    show_menu(window, at, None, false, items, cx);
}

/// [`open_menu`], the menu marked `testid`.
pub fn open_named_menu(
    window: &Window,
    at: Point<Pixels>,
    testid: &'static str,
    items: Vec<MenuItem>,
    cx: &mut App,
) {
    show_menu(window, at, Some(testid), false, items, cx);
}

/// [`open_named_menu`], the menu's right edge at `at`: under a trigger aligned to its end.
pub fn open_named_menu_ending(
    window: &Window,
    at: Point<Pixels>,
    testid: &'static str,
    items: Vec<MenuItem>,
    cx: &mut App,
) {
    show_menu(window, at, Some(testid), true, items, cx);
}

/// Whether the window's context menu is open: a press on it is not a press outside what opened it.
pub fn menu_open(window: &Window, cx: &App) -> bool {
    OverlayRegistry::of(window.window_handle().window_id(), cx)
        .is_some_and(|overlays| overlays.menu.read(cx).is_open())
}

fn show_menu(
    window: &Window,
    at: Point<Pixels>,
    testid: Option<&'static str>,
    align_end: bool,
    items: Vec<MenuItem>,
    cx: &mut App,
) {
    if items.is_empty() {
        return;
    }
    if let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) {
        overlays.menu.update(cx, |menu, cx| {
            menu.open_at(at, items, None, cx);
            if let Some(testid) = testid {
                menu.set_testid(testid, cx);
            }
            if align_end {
                menu.align_end(cx);
            }
        });
    }
}

/// The overlays of the window the user is in, else of any open one.
pub(super) fn active(map: &Map, cx: &App) -> Option<WindowOverlays> {
    let overlays = map.borrow();
    cx.active_window()
        .and_then(|window| overlays.get(&window.window_id()))
        .or_else(|| overlays.values().next())
        .cloned()
}
