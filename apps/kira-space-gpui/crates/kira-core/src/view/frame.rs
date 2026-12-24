//! The workbench frame bound to a window's layout and mode: the active module's side panel and
//! start view, the tab strip and its tabs' views, the bottom panel and the status bar.

use std::collections::HashMap;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, EntityId, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use kira_i18n::messages::catalog::{space, workbench};
use kira_ui::controls::empty_state;
use kira_ui::mark::mark;
use kira_ui::panel::{status_bar, workbench_frame};

use super::new_tab;
use super::tabs::TabStripView;
use crate::commands::{Commands, Registration};
use crate::dialogs::context_menu::ContextMenu;
use crate::shortcuts::ShortcutId;
use crate::slices::{Contributions, ModuleDef, SliceWindow, Slices, StatusSide, ViewFactory};
use crate::text::t;
use crate::windows::WindowRole;

/// Test handle of the status bar.
pub const STATUS_BAR_ID: &str = "status-bar";

#[derive(Default)]
struct ModuleViews {
    panel: Option<AnyView>,
    start: Option<AnyView>,
    main: Option<AnyView>,
}

pub struct WorkbenchFrameView {
    win: SliceWindow,
    slices: Slices,
    tab_strip: Entity<TabStripView>,
    title_bar: Option<AnyView>,
    bottom: Option<AnyView>,
    status: Vec<(StatusSide, AnyView)>,
    /// Built at a module's first show, kept while the window lives.
    modules: HashMap<&'static str, ModuleViews>,
    /// By tab id; dropped with the tab.
    tabs: HashMap<String, AnyView>,
    /// The main view drawn last.
    drawn: Option<EntityId>,
    /// `app.new` in the git module; studio and the board hold their own.
    new_chord: Option<Registration>,
    /// The layers over the frame: dialogs, menus, toasts.
    overlays: Vec<AnyView>,
    _subscriptions: Vec<Subscription>,
}

impl WorkbenchFrameView {
    pub fn new(
        win: SliceWindow,
        slices: Slices,
        menu: Entity<ContextMenu>,
        overlays: Vec<AnyView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let stores = &win.stores;
        let tab_strip = {
            let (tabs, workspace) = (stores.tabs.clone(), stores.workspace.clone());
            cx.new(|cx| TabStripView::new(tabs, workspace, menu, cx))
        };
        let subscriptions = vec![
            cx.observe(&stores.layout, |_, _, cx| cx.notify()),
            cx.observe(&stores.mode, |_, _, cx| cx.notify()),
            cx.observe(&stores.tabs, |_, _, cx| cx.notify()),
            cx.observe(&stores.workspace, |_, _, cx| cx.notify()),
        ];
        let added = cx
            .try_global::<Contributions>()
            .cloned()
            .unwrap_or_default();
        let title_bar = added.title_bar.map(|view| view(&win, window, cx));
        let bottom = added.bottom_panel.map(|view| view(&win, window, cx));
        let status = added
            .status_items
            .iter()
            .map(|item| (item.side, (item.view)(&win, window, cx)))
            .collect();
        Self {
            win,
            slices,
            tab_strip,
            title_bar,
            bottom,
            status,
            modules: HashMap::new(),
            tabs: HashMap::new(),
            drawn: None,
            new_chord: None,
            overlays,
            _subscriptions: subscriptions,
        }
    }

    fn module_views(
        &mut self,
        module: &ModuleDef,
        window: &mut Window,
        cx: &mut App,
    ) -> &ModuleViews {
        let win = &self.win;
        self.modules.entry(module.mode).or_insert_with(|| {
            let mut build =
                |factory: &Option<ViewFactory>| factory.as_ref().map(|view| view(win, window, cx));
            ModuleViews {
                panel: build(&module.panel),
                start: build(&module.start),
                main: build(&module.main),
            }
        })
    }

    fn hold_new_chord(&mut self, git: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !git {
            self.new_chord = None;
        } else if self.new_chord.is_none() {
            let (tabs, workspace) = (
                self.win.stores.tabs.clone(),
                self.win.stores.workspace.clone(),
            );
            self.new_chord = Some(Commands::register(
                window,
                ShortcutId::AppNew,
                move |_, cx| {
                    let slot = workspace.read(cx).visible_workspace(cx);
                    if let Some(target) = new_tab::target(&slot, cx) {
                        target.open(&tabs, &workspace, cx);
                    }
                },
                cx,
            ));
        }
    }

    /// The view of the visible workspace's active tab.
    fn tab_view(&mut self, window: &mut Window, cx: &mut App) -> Option<AnyView> {
        let key = self.win.stores.workspace.read(cx).visible_workspace(cx);
        let store = self.win.stores.tabs.read(cx);
        self.tabs.retain(|id, _| store.tab(id).is_some());
        let tab = store.tab(store.active_id(&key)?)?.clone();
        if let Some(view) = self.tabs.get(&tab.id) {
            return Some(view.clone());
        }
        let view = self.slices.tab_view(&tab, &self.win, window, cx)?;
        self.tabs.insert(tab.id, view.clone());
        Some(view)
    }
}

impl Render for WorkbenchFrameView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.win.stores.layout.read(cx).layout(cx);
        let bottom_shown = self.win.stores.layout.read(cx).operations_visible();
        let mode = self.win.stores.mode.read(cx).active().to_owned();
        let sizes = self.win.stores.layout.read(cx).sizes_for(&mode, cx);
        self.hold_new_chord(
            mode == "git" && self.win.role(cx) != WindowRole::OpenedFiles,
            window,
            cx,
        );
        // The files window shows file tabs alone: no module, panels or new-tab button.
        let files = self.win.role(cx) == WindowRole::OpenedFiles;
        let module = cx
            .try_global::<Contributions>()
            .and_then(|added| added.modules.iter().find(|m| m.mode == mode))
            .filter(|_| !files)
            .cloned();
        let (full, tab_strip) = module
            .as_ref()
            .map_or((false, true), |m| (m.full, m.tab_strip && !m.full));
        let (panel, start, main) = module.as_ref().map_or((None, None, None), |m| {
            let views = self.module_views(m, window, cx);
            (views.panel.clone(), views.start.clone(), views.main.clone())
        });
        let main = main
            .or_else(|| tab_strip.then(|| self.tab_view(window, cx)).flatten())
            .or(start);
        let drawn = main.as_ref().map(AnyView::entity_id);
        if self.drawn != drawn {
            self.drawn = drawn;
            Commands::release_view(window, cx);
        }

        let mut frame = workbench_frame("workbench-shell")
            .divider_labels(
                t(cx, workbench::SHELL_RESIZE_PROJECT_LABEL, &[]),
                t(cx, workbench::SHELL_RESIZE_OPS_LABEL, &[]),
            )
            .sidebar_width(sizes.project.width as f32)
            .bottom_height(sizes.operations.height as f32)
            .on_sidebar_resize({
                let (store, mode) = (self.win.stores.layout.clone(), mode.clone());
                move |width, _, cx| {
                    store.update(cx, |s, cx| s.set_project_width(&mode, width.into(), cx));
                }
            })
            .on_bottom_resize({
                let (store, mode) = (self.win.stores.layout.clone(), mode.clone());
                move |height, _, cx| {
                    store.update(cx, |s, cx| {
                        s.set_operations_height(&mode, height.into(), cx)
                    });
                }
            });
        if files {
            frame = frame.tabs(mark(
                "opened-files-tabs",
                div().child(self.tab_strip.clone()),
            ));
        } else if tab_strip {
            frame = frame.tabs(self.tab_strip.clone());
        }
        if let Some(title_bar) = &self.title_bar {
            frame = frame.title_bar(title_bar.clone());
        }
        if let Some(panel) = panel.filter(|_| !full && layout.panel.project.visible) {
            frame = frame.sidebar(panel);
        }
        if let Some(main) = main {
            frame = frame.main(main);
        } else if files {
            frame = frame.main(no_files(cx));
        }
        if let Some(bottom) = self.bottom.clone().filter(|_| bottom_shown) {
            frame = frame.bottom(bottom);
        }
        // Neither the status bar's handle nor its items belong to the files window.
        let mut bar = status_bar(if files {
            "files-status-bar"
        } else {
            STATUS_BAR_ID
        });
        for (side, view) in self.status.iter().filter(|_| !files) {
            bar = match side {
                StatusSide::Left => bar.left(view.clone()),
                StatusSide::Right => bar.right(view.clone()),
            };
        }
        let root = div()
            .relative()
            .size_full()
            .child(frame.status(bar))
            .children(self.overlays.iter().cloned());
        if files {
            mark("opened-files-window", root).into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

fn no_files(cx: &App) -> AnyElement {
    let words = empty_state(t(cx, space::OPENED_FILES_WINDOW_EMPTY_TITLE, &[]))
        .icon("file")
        .description(t(cx, space::OPENED_FILES_WINDOW_EMPTY_BODY, &[]))
        .fill(true);
    mark("opened-files-empty", div().size_full().child(words)).into_any_element()
}
