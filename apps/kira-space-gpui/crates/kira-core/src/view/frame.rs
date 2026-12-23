//! The workbench frame bound to a window's layout and mode: the sidebar's visibility and width,
//! the operations panel, the tab strip and the regions the slices fill.

use gpui::{
    AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use kira_ui::panel::workbench_frame;

use super::tabs::TabStripView;
use super::window_boot::WindowStores;
use crate::dialogs::context_menu::ContextMenu;

/// The regions a slice or the app fills. An empty one draws nothing.
#[derive(Clone, Default)]
pub struct FrameParts {
    pub title_bar: Option<AnyView>,
    pub sidebar: Option<AnyView>,
    pub main: Option<AnyView>,
    pub bottom: Option<AnyView>,
    pub status: Option<AnyView>,
}

pub struct WorkbenchFrameView {
    stores: WindowStores,
    tab_strip: Entity<TabStripView>,
    parts: FrameParts,
    /// The layers over the frame: dialogs, menus, toasts.
    overlays: Vec<AnyView>,
    _subscriptions: Vec<Subscription>,
}

impl WorkbenchFrameView {
    pub fn new(
        stores: WindowStores,
        parts: FrameParts,
        menu: Entity<ContextMenu>,
        overlays: Vec<AnyView>,
        cx: &mut Context<Self>,
    ) -> Self {
        let tab_strip = {
            let (tabs, workspace) = (stores.tabs.clone(), stores.workspace.clone());
            cx.new(|cx| TabStripView::new(tabs, workspace, menu, cx))
        };
        let subscriptions = vec![
            cx.observe(&stores.layout, |_, _, cx| cx.notify()),
            cx.observe(&stores.mode, |_, _, cx| cx.notify()),
        ];
        Self {
            stores,
            tab_strip,
            parts,
            overlays,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for WorkbenchFrameView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.stores.layout.read(cx).layout(cx);
        let mode = self.stores.mode.read(cx).active().to_owned();
        let sizes = self.stores.layout.read(cx).sizes_for(&mode, cx);
        let mut frame = workbench_frame("workbench")
            .tabs(self.tab_strip.clone())
            .sidebar_width(sizes.project.width as f32)
            .bottom_height(sizes.operations.height as f32)
            .on_sidebar_resize({
                let (store, mode) = (self.stores.layout.clone(), mode.clone());
                move |width, _, cx| {
                    store.update(cx, |s, cx| s.set_project_width(&mode, width.into(), cx));
                }
            })
            .on_bottom_resize({
                let (store, mode) = (self.stores.layout.clone(), mode.clone());
                move |height, _, cx| {
                    store.update(cx, |s, cx| {
                        s.set_operations_height(&mode, height.into(), cx)
                    });
                }
            });
        if let Some(title_bar) = &self.parts.title_bar {
            frame = frame.title_bar(title_bar.clone());
        }
        if let Some(sidebar) = self
            .parts
            .sidebar
            .clone()
            .filter(|_| layout.panel.project.visible)
        {
            frame = frame.sidebar(sidebar);
        }
        if let Some(main) = &self.parts.main {
            frame = frame.main(main.clone());
        }
        if let Some(bottom) = &self.parts.bottom {
            frame = frame.bottom(bottom.clone());
        }
        if let Some(status) = &self.parts.status {
            frame = frame.status(status.clone());
        }
        div()
            .relative()
            .size_full()
            .child(frame)
            .children(self.overlays.iter().cloned())
    }
}
