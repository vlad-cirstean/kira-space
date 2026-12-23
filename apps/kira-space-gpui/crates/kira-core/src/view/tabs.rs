//! The tab strip bound to a window's tab store: each tab's title, icon, rail, badge and flags come
//! from its kind, and the close, move and activate gestures go to the store, which asks the
//! discard question once for what it closes.

use gpui::{App, Context, Entity, IntoElement, Render, SharedString, Subscription, Window};
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::panel::{TabItem, tab_strip};
use kira_wire::model::TabRecord;

use super::hue::hue;
use crate::dialogs::context_menu::{ContextMenu, Entry, MenuItem};
use crate::tabs::TabIcon;
use crate::tabs::store::TabsStore;
use crate::text::t;
use crate::workspace::WorkspaceStore;

/// Test handle of the strip.
pub const TEST_ID: &str = "tab-strip";

/// The strip's tabs of workspace slot `key`, in order.
pub fn tab_items(store: &TabsStore, key: &str, cx: &App) -> Vec<TabItem> {
    let active = store.active_id(key);
    store
        .tabs_for_workspace(key)
        .into_iter()
        .map(|tab| {
            let kind = store.kind(&tab.kind);
            let title = kind.map_or_else(
                || SharedString::from(tab.kind.clone()),
                |k| k.title(tab, cx),
            );
            let mut item = TabItem::new(tab.id.clone(), title)
                .active(active == Some(tab.id.as_str()))
                .preview(store.is_preview(&tab.id));
            let Some(kind) = kind else { return item };
            item = item
                .dirty(kind.is_dirty(&tab.id, cx))
                .pinned(kind.pinned())
                .rail(kind.rail_colour(tab).as_deref().and_then(hue));
            item = match kind.icon(tab, cx) {
                TabIcon::Named(name) => item.icon(name),
                TabIcon::File(_) => item.icon("file"),
            };
            match kind.badge(tab, cx) {
                Some(badge) => item.badge(badge.icon, badge.tooltip),
                None => item,
            }
        })
        .collect()
}

fn entry(id: &str, label: SharedString) -> Entry {
    Entry {
        id: id.to_owned().into(),
        label,
        ..Entry::default()
    }
}

/// The right-click menu of one tab: the closes, a copy, then what its kind adds.
pub fn tab_menu(store: &Entity<TabsStore>, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
    let (id, key) = (tab.id.clone(), store.read(cx).key_of(tab));
    let say = |message, cx: &App| SharedString::from(t(cx, message, &[]));
    let item = |name: &str,
                label: SharedString,
                run: fn(&mut TabsStore, &str, &str, &mut Context<TabsStore>)| {
        let (store, id, key) = (store.clone(), id.clone(), key.clone());
        MenuItem::item(entry(name, label), move |cx: &mut App| {
            store.update(cx, |s, cx| run(s, &id, &key, cx));
        })
    };
    let mut items = vec![
        item(
            "close",
            say(common::ACTION_CLOSE_LABEL, cx),
            |s, id, _, cx| {
                s.close_tab(id, cx).detach();
            },
        ),
        item(
            "close-others",
            say(common::ACTION_CLOSE_OTHERS_LABEL, cx),
            |s, id, _, cx| s.close_others(id, cx).detach(),
        ),
        item(
            "close-to-the-right",
            say(common::ACTION_CLOSE_TO_THE_RIGHT_LABEL, cx),
            |s, id, _, cx| s.close_to_the_right(id, cx).detach(),
        ),
        item(
            "close-all",
            say(common::ACTION_CLOSE_ALL_LABEL, cx),
            |s, _, key, cx| {
                s.close_all(key, cx).detach();
            },
        ),
        MenuItem::Separator,
        item(
            "duplicate",
            say(workbench::TAB_STRIP_DUPLICATE_LABEL, cx),
            |s, id, _, cx| {
                s.duplicate(id, cx);
            },
        ),
    ];
    if let Some(kind) = store.read(cx).kind(&tab.kind) {
        let extras = kind.menu_extras(tab, cx);
        if !extras.is_empty() {
            items.push(MenuItem::Separator);
            items.extend(extras);
        }
    }
    items
}

pub struct TabStripView {
    store: Entity<TabsStore>,
    workspace: Entity<WorkspaceStore>,
    menu: Entity<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl TabStripView {
    pub fn new(
        store: Entity<TabsStore>,
        workspace: Entity<WorkspaceStore>,
        menu: Entity<ContextMenu>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            workspace,
            menu,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for TabStripView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = self.workspace.read(cx).visible_workspace(cx);
        let items = tab_items(self.store.read(cx), &key, cx);
        let (activate, close, moved) = (self.store.clone(), self.store.clone(), self.store.clone());
        let (menus, menu) = (self.store.clone(), self.menu.clone());
        tab_strip(TEST_ID, items)
            .on_activate(move |id, _, cx| activate.update(cx, |s, cx| s.activate(id, cx)))
            .on_close(move |id, _, cx| {
                // A dirty tab asks first; a decline leaves it open.
                close.update(cx, |s, cx| s.close_tab(id, cx)).detach();
            })
            .on_move(move |from, to, _, cx| moved.update(cx, |s, cx| s.move_tab(from, to, cx)))
            .on_context_menu(move |id, at, _, cx| {
                let Some(tab) = menus.read(cx).tab(id).cloned() else {
                    return;
                };
                let items = tab_menu(&menus, &tab, cx);
                menu.update(cx, |menu, cx| menu.open_at(at, items, None, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui::{AppContext as _, TestAppContext};
    use kira_backend::Backend;
    use kira_backend::fake::Fake;
    use kira_query::{client, hub};
    use serde_json::json;

    use super::*;
    use crate::behaviour::view_state::KeptState;
    use crate::clock::Clock;
    use crate::tabs::OpenTab;
    use crate::tabs::kinds::{SpaceKind, SpaceTabHooks};
    use crate::windows::{FlushBarriers, WindowIdentity, WindowRole};

    struct Hooks;

    impl SpaceTabHooks for Hooks {
        fn repo_name(&self, _: &str, _: &App) -> Option<SharedString> {
            Some("Kira".into())
        }
        fn file_dirty(&self, _: &str, _: &App) -> bool {
            true
        }
        fn drop_file(&self, _: &str, _: &mut App) {}
        fn drop_terminal(&self, _: &str, _: &mut App) {}
    }

    #[gpui::test]
    fn the_strip_shows_what_each_kind_says_of_its_tab(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.answer_later();
        let backend: Arc<dyn Backend> = fake.clone();
        let store = cx.update(|cx| {
            client::install(backend, cx);
            hub::install(fake.events(), cx);
            Clock::install_system(cx);
            FlushBarriers::install(cx);
            cx.set_global(KeptState::default());
            cx.new(|cx| {
                TabsStore::new(
                    WindowIdentity::new("w1", WindowRole::Main),
                    SpaceKind::all(Rc::new(Hooks)),
                    cx,
                )
            })
        });
        store.update(cx, |s, cx| s.apply_listed(Vec::new(), cx));
        let open = |kind: &str, path: &str, preview: bool, cx: &mut TestAppContext| {
            store.update(cx, |s, cx| {
                s.open(
                    OpenTab {
                        kind: kind.into(),
                        path: path.into(),
                        state: json!({"revealLine": null, "markdownReading": false, "rev": null}),
                        workspace_id: Some("r".into()),
                        preview,
                        ..OpenTab::default()
                    },
                    cx,
                )
            });
        };
        open("repo-file", "src/a.rs", true, cx);
        open("repo-graph", "", false, cx);
        let items = cx.update(|cx| tab_items(store.read(cx), "r", cx));
        assert_eq!(items.len(), 2);
        let (graph, file) = (&items[0], &items[1]);
        assert!(
            graph.pinned && !graph.dirty,
            "the graph sorts first, pinned"
        );
        assert!(file.dirty && file.preview && !file.pinned);
        assert_eq!(file.title, "a.rs");
    }
}
