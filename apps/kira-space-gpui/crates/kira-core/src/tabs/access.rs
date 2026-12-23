//! The tabs of every window as other concerns reach them, through [`TabAccess`].

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Entity, Global};
use kira_wire::model::TabRecord;

use super::store::TabsStore;
use super::{OpenTab, Opened, TabAccess, Tabs};
use crate::windows::WindowRole;

/// The open windows' stores. A query about a workspace goes to the main window's store, which owns
/// the repository workspaces; `find` and `activate` look in every window.
#[derive(Default)]
pub struct AppTabs {
    stores: RefCell<Vec<(String, Entity<TabsStore>)>>,
}

/// The registry, set at boot next to [`Tabs`].
#[derive(Clone)]
pub struct TabStores(Rc<AppTabs>);

impl Global for TabStores {}

impl TabStores {
    /// Sets the registry and the [`Tabs`] global that reads it.
    pub fn install(cx: &mut App) {
        let app = Rc::new(AppTabs::default());
        cx.set_global(Tabs(app.clone()));
        cx.set_global(Self(app));
    }

    pub fn register(window_key: &str, store: Entity<TabsStore>, cx: &mut App) {
        let mut stores = cx.global::<Self>().0.stores.borrow_mut();
        stores.retain(|(key, _)| key != window_key);
        stores.push((window_key.to_owned(), store));
    }

    pub fn unregister(window_key: &str, cx: &mut App) {
        cx.global::<Self>()
            .0
            .stores
            .borrow_mut()
            .retain(|(key, _)| key != window_key);
    }

    pub fn store(window_key: &str, cx: &App) -> Option<Entity<TabsStore>> {
        cx.global::<Self>()
            .0
            .stores
            .borrow()
            .iter()
            .find(|(key, _)| key == window_key)
            .map(|(_, store)| store.clone())
    }
}

impl AppTabs {
    fn all(&self) -> Vec<Entity<TabsStore>> {
        self.stores
            .borrow()
            .iter()
            .map(|(_, s)| s.clone())
            .collect()
    }

    fn main(&self, cx: &App) -> Option<Entity<TabsStore>> {
        let all = self.all();
        all.iter()
            .find(|s| s.read(cx).window().role == WindowRole::Main)
            .or_else(|| all.first())
            .cloned()
    }

    fn holding(&self, id: &str, cx: &App) -> Option<Entity<TabsStore>> {
        self.all()
            .into_iter()
            .find(|s| s.read(cx).tab(id).is_some())
    }
}

impl TabAccess for AppTabs {
    fn find(&self, id: &str, cx: &App) -> Option<TabRecord> {
        self.holding(id, cx)?.read(cx).tab(id).cloned()
    }

    fn list(&self, workspace: &str, cx: &App) -> Vec<TabRecord> {
        self.main(cx).map_or_else(Vec::new, |store| {
            store
                .read(cx)
                .tabs_for_workspace(workspace)
                .into_iter()
                .cloned()
                .collect()
        })
    }

    fn active_id(&self, workspace: &str, cx: &App) -> Option<String> {
        self.main(cx)?
            .read(cx)
            .active_id(workspace)
            .map(str::to_owned)
    }

    fn activate(&self, id: &str, cx: &mut App) {
        if let Some(store) = self.holding(id, cx) {
            store.update(cx, |store, cx| store.activate(id, cx));
        }
    }

    fn open(&self, tab: OpenTab, cx: &mut App) -> Opened {
        match self.main(cx) {
            Some(store) => store.update(cx, |store, cx| store.open(tab, cx)),
            None => Opened {
                id: String::new(),
                reused: false,
            },
        }
    }
}
