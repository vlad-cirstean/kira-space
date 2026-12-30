//! Panel sizes and visibility, shared by every window. A change shows at once and is written after
//! a quiet moment; the backend's state, when it changes, replaces the local one with the unsent
//! changes on top.

use std::cell::RefCell;

use gpui::{App, Context};
use kira_query::client;
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{self, LayoutSetArgs};
use kira_wire::channels;
use kira_wire::model::{
    Layout, LayoutPanel, LayoutPatch, OperationsSize, OperationsSizePatch, PanelAde, PanelAdePatch,
    PanelCellEditor, PanelCellEditorPatch, PanelProject, PanelProjectPatch, PanelSizes,
    PanelSizesPatch, PanelsPatch, ProjectSize, ProjectSizePatch,
};

use crate::log;
use crate::mode::PERSIST_DELAY;
use crate::timer::Debounce;
use kira_ui::scale::{CELL_EDITOR_PANEL_H, OPERATIONS_PANEL_H, PROJECT_PANEL_W};

pub fn default_panel_sizes() -> PanelSizes {
    PanelSizes {
        project: ProjectSize {
            width: f64::from(PROJECT_PANEL_W),
            width_user_set: false,
        },
        operations: OperationsSize {
            height: f64::from(OPERATIONS_PANEL_H),
        },
    }
}

pub fn default_layout() -> Layout {
    Layout {
        panel: LayoutPanel {
            project: PanelProject { visible: true },
            ade: PanelAde {
                width: 0.0,
                side_open: true,
                side_width: 0.0,
            },
            cell_editor: PanelCellEditor {
                height: f64::from(CELL_EDITOR_PANEL_H),
            },
        },
        modes: Default::default(),
    }
}

/// `new` where `over` has a value.
fn set<T: Clone>(slot: &mut T, over: Option<&T>) {
    if let Some(value) = over {
        slot.clone_from(value);
    }
}

fn apply(layout: &mut Layout, patch: &LayoutPatch) {
    if let Some(panel) = &patch.panel {
        if let Some(project) = &panel.project {
            set(&mut layout.panel.project.visible, project.visible.as_ref());
        }
        if let Some(ade) = &panel.ade {
            set(&mut layout.panel.ade.width, ade.width.as_ref());
            set(&mut layout.panel.ade.side_open, ade.side_open.as_ref());
            set(&mut layout.panel.ade.side_width, ade.side_width.as_ref());
        }
        if let Some(cell) = &panel.cell_editor {
            set(&mut layout.panel.cell_editor.height, cell.height.as_ref());
        }
    }
    for (mode, sizes) in &patch.modes {
        let entry = layout
            .modes
            .entry(mode.clone())
            .or_insert_with(default_panel_sizes);
        if let Some(project) = &sizes.project {
            set(&mut entry.project.width, project.width.as_ref());
            set(
                &mut entry.project.width_user_set,
                project.width_user_set.as_ref(),
            );
        }
        if let Some(operations) = &sizes.operations {
            set(&mut entry.operations.height, operations.height.as_ref());
        }
    }
}

fn or<T: Clone>(newer: Option<T>, older: Option<T>) -> Option<T> {
    newer.or(older)
}

/// `newer` over `older`, field by field.
fn merge(older: LayoutPatch, newer: &LayoutPatch) -> LayoutPatch {
    let mut modes = older.modes;
    for (mode, sizes) in &newer.modes {
        let old = modes.remove(mode).unwrap_or_default();
        let project = match (&sizes.project, old.project) {
            (None, old) => old,
            (Some(new), old) => {
                let old = old.unwrap_or_default();
                Some(ProjectSizePatch {
                    width: or(new.width, old.width),
                    width_user_set: or(new.width_user_set, old.width_user_set),
                })
            }
        };
        let operations = match (&sizes.operations, old.operations) {
            (None, old) => old,
            (Some(new), old) => Some(OperationsSizePatch {
                height: or(new.height, old.and_then(|o| o.height)),
            }),
        };
        modes.insert(
            mode.clone(),
            PanelSizesPatch {
                project,
                operations,
            },
        );
    }
    let panel = match (&newer.panel, older.panel) {
        (None, old) => old,
        (Some(new), old) => {
            let old = old.unwrap_or_default();
            Some(PanelsPatch {
                project: match (&new.project, old.project) {
                    (Some(n), o) => Some(PanelProjectPatch {
                        visible: or(n.visible, o.and_then(|o| o.visible)),
                    }),
                    (None, o) => o,
                },
                ade: match (&new.ade, old.ade) {
                    (Some(n), o) => {
                        let o = o.unwrap_or_default();
                        Some(PanelAdePatch {
                            width: or(n.width, o.width),
                            side_open: or(n.side_open, o.side_open),
                            side_width: or(n.side_width, o.side_width),
                        })
                    }
                    (None, o) => o,
                },
                cell_editor: match (&new.cell_editor, old.cell_editor) {
                    (Some(n), o) => Some(PanelCellEditorPatch {
                        height: or(n.height, o.and_then(|o| o.height)),
                    }),
                    (None, o) => o,
                },
            })
        }
    };
    LayoutPatch { panel, modes }
}

struct Local {
    layout: Layout,
    /// The backend state `layout` was last built from.
    remote_seen: Option<Layout>,
}

pub struct LayoutStore {
    live: Hydrated<Layout>,
    local: RefCell<Local>,
    /// Changes not yet sent.
    pending: RefCell<LayoutPatch>,
    write: Debounce<Self>,
    /// Per window, never saved.
    operations_visible: bool,
}

impl LayoutStore {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let live = hydrate(
            channels::LAYOUT_CHANGED,
            bridge::LAYOUT_SERVICE_GET_ALL,
            [],
            cx,
        );
        // Redraw when the backend's state changes.
        live.observe(cx).detach();
        Self {
            live,
            local: RefCell::new(Local {
                layout: default_layout(),
                remote_seen: None,
            }),
            pending: RefCell::default(),
            write: Debounce::new(PERSIST_DELAY),
            operations_visible: false,
        }
    }

    /// The layout on screen: the backend's, a change of it replacing the local one with the unsent
    /// changes kept on top.
    pub fn layout(&self, cx: &App) -> Layout {
        let remote = self.live.state(cx).value.clone();
        let mut local = self.local.borrow_mut();
        if let Some(remote) = remote
            && local.remote_seen.as_ref() != Some(&remote)
        {
            local.layout = remote.clone();
            apply(&mut local.layout, &self.pending.borrow());
            local.remote_seen = Some(remote);
        }
        local.layout.clone()
    }

    /// The panel sizes of a module; a module never saved uses the defaults.
    pub fn sizes_for(&self, mode: &str, cx: &App) -> PanelSizes {
        self.layout(cx)
            .modes
            .get(mode)
            .cloned()
            .unwrap_or_else(default_panel_sizes)
    }

    /// Shows the change now and sends it after a quiet moment.
    pub fn patch(&mut self, patch: LayoutPatch, cx: &mut Context<Self>) {
        let _ = self.layout(cx);
        apply(&mut self.local.borrow_mut().layout, &patch);
        let merged = merge(std::mem::take(&mut *self.pending.borrow_mut()), &patch);
        *self.pending.borrow_mut() = merged;
        self.write.call(cx, |store, cx| store.send(cx));
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let patch = std::mem::take(&mut *self.pending.borrow_mut());
        let call = client::call(bridge::LAYOUT_SERVICE_SET, (LayoutSetArgs { patch },), cx);
        log::fire(call, "layout", "cannot save the layout", cx);
    }

    pub fn operations_visible(&self) -> bool {
        self.operations_visible
    }

    pub fn toggle_operations_panel(&mut self, cx: &mut Context<Self>) {
        self.operations_visible = !self.operations_visible;
        cx.notify();
    }

    pub fn show_operations_panel(&mut self, cx: &mut Context<Self>) {
        self.operations_visible = true;
        cx.notify();
    }

    pub fn show_project_panel(&mut self, cx: &mut Context<Self>) {
        if !self.layout(cx).panel.project.visible {
            self.toggle_project_panel(cx);
        }
    }

    pub fn toggle_project_panel(&mut self, cx: &mut Context<Self>) {
        let visible = self.layout(cx).panel.project.visible;
        self.patch(
            LayoutPatch {
                panel: Some(PanelsPatch {
                    project: Some(PanelProjectPatch {
                        visible: Some(!visible),
                    }),
                    ..PanelsPatch::default()
                }),
                ..LayoutPatch::default()
            },
            cx,
        );
    }

    /// A drag of the resize handle: the width is the user's from now on.
    pub fn set_project_width(&mut self, mode: &str, width: f64, cx: &mut Context<Self>) {
        self.patch_mode(
            mode,
            PanelSizesPatch {
                project: Some(ProjectSizePatch {
                    width: Some(width),
                    width_user_set: Some(true),
                }),
                operations: None,
            },
            cx,
        );
    }

    /// Widens a panel the user never resized to `min_width`; leaves the user flag alone.
    pub fn ensure_review_panel_width(
        &mut self,
        mode: &str,
        min_width: f64,
        cx: &mut Context<Self>,
    ) {
        let project = self.sizes_for(mode, cx).project;
        if project.width_user_set || project.width >= min_width {
            return;
        }
        self.patch_mode(
            mode,
            PanelSizesPatch {
                project: Some(ProjectSizePatch {
                    width: Some(min_width),
                    width_user_set: None,
                }),
                operations: None,
            },
            cx,
        );
    }

    pub fn set_operations_height(&mut self, mode: &str, height: f64, cx: &mut Context<Self>) {
        self.patch_mode(
            mode,
            PanelSizesPatch {
                project: None,
                operations: Some(OperationsSizePatch {
                    height: Some(height),
                }),
            },
            cx,
        );
    }

    pub fn set_cell_editor_height(&mut self, height: f64, cx: &mut Context<Self>) {
        self.patch(
            LayoutPatch {
                panel: Some(PanelsPatch {
                    cell_editor: Some(PanelCellEditorPatch {
                        height: Some(height),
                    }),
                    ..PanelsPatch::default()
                }),
                ..LayoutPatch::default()
            },
            cx,
        );
    }

    /// The width of the ADE panel; 0 lists at 400px.
    pub fn set_ade_width(&mut self, width: f64, cx: &mut Context<Self>) {
        self.patch_ade(
            PanelAdePatch {
                width: Some(width),
                ..PanelAdePatch::default()
            },
            cx,
        );
    }

    pub fn show_ade_side(&mut self, cx: &mut Context<Self>) {
        if !self.layout(cx).panel.ade.side_open {
            self.toggle_ade_side(cx);
        }
    }

    pub fn toggle_ade_side(&mut self, cx: &mut Context<Self>) {
        let open = self.layout(cx).panel.ade.side_open;
        self.patch_ade(
            PanelAdePatch {
                side_open: Some(!open),
                ..PanelAdePatch::default()
            },
            cx,
        );
    }

    /// The width of the details side of the ADE panel; 0 is its default.
    pub fn set_ade_side_width(&mut self, width: f64, cx: &mut Context<Self>) {
        self.patch_ade(
            PanelAdePatch {
                side_width: Some(width),
                ..PanelAdePatch::default()
            },
            cx,
        );
    }

    fn patch_ade(&mut self, ade: PanelAdePatch, cx: &mut Context<Self>) {
        self.patch(
            LayoutPatch {
                panel: Some(PanelsPatch {
                    ade: Some(ade),
                    ..PanelsPatch::default()
                }),
                ..LayoutPatch::default()
            },
            cx,
        );
    }

    fn patch_mode(&mut self, mode: &str, sizes: PanelSizesPatch, cx: &mut Context<Self>) {
        self.patch(
            LayoutPatch {
                modes: [(mode.to_owned(), sizes)].into(),
                ..LayoutPatch::default()
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use gpui::{AppContext as _, Entity, TestAppContext};
    use kira_backend::fake::Fake;
    use kira_backend::message::Event;
    use kira_wire::bridge::LayoutSetArgs;
    use kira_wire::{bridge, channels};
    use serde_json::json;

    use super::{LayoutStore, default_layout};

    fn setup(cx: &mut TestAppContext) -> (Arc<Fake>, Entity<LayoutStore>) {
        let fake = Fake::new();
        fake.on(bridge::LAYOUT_SERVICE_GET_ALL, |_: [(); 0]| {
            Ok(super::default_layout())
        });
        fake.on(bridge::LAYOUT_SERVICE_SET, |_: (LayoutSetArgs,)| {
            Ok(super::default_layout())
        });
        let store = cx.update(|cx| {
            crate::testing::install_backend(&fake, cx);
            cx.new(LayoutStore::new)
        });
        cx.run_until_parked();
        (fake, store)
    }

    #[gpui::test]
    fn unsent_changes_survive_the_backends_echo_and_go_out_once(cx: &mut TestAppContext) {
        let (fake, store) = setup(cx);
        store.update(cx, |s, cx| {
            s.set_project_width("git", 300.0, cx);
            s.set_project_width("git", 320.0, cx);
            s.set_operations_height("git", 150.0, cx);
        });
        // The backend pushes a layout that does not know the drag yet.
        let mut remote = default_layout();
        remote.panel.cell_editor.height = 99.0;
        fake.emit(Event {
            channel: channels::LAYOUT_CHANGED.name().into(),
            window: None,
            focused: false,
            payload: serde_json::to_value(remote).unwrap(),
        });
        cx.run_until_parked();
        let seen = store.read_with(cx, |s, cx| s.layout(cx));
        assert_eq!(seen.panel.cell_editor.height, 99.0);
        assert_eq!(seen.modes["git"].project.width, 320.0);
        assert!(seen.modes["git"].project.width_user_set);
        assert_eq!(seen.modes["git"].operations.height, 150.0);
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let sets: Vec<_> = fake
            .calls()
            .into_iter()
            .filter(|c| c.method == "LayoutService.Set")
            .collect();
        assert_eq!(sets.len(), 1);
        assert_eq!(
            sets[0].args[0]["patch"],
            json!({"modes": {"git": {
                "project": {"width": 320.0, "widthUserSet": true},
                "operations": {"height": 150.0}
            }}})
        );
    }
}
