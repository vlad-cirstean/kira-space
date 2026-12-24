//! Open tabs: the kinds they come in, and how other concerns reach them.

pub mod access;
pub mod buffers;
pub mod kinds;
pub mod repo;
pub mod runtime;
pub mod save;
pub mod selection;
pub mod state;
pub mod store;
pub mod window_move;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui::{App, Global, SharedString, Subscription, Task};
use kira_wire::Json;
use kira_wire::model::TabRecord;

use crate::dialogs::context_menu::MenuItem;

/// What a tab shows as its icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabIcon {
    /// A codicon name.
    Named(SharedString),
    /// The file whose icon it is.
    File(SharedString),
}

/// A marker beside a tab's title: a codicon with a tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabBadge {
    pub icon: SharedString,
    pub tooltip: SharedString,
}

/// Draws the tab strip again.
pub type Redraw = Rc<dyn Fn(&mut App)>;

/// One kind of tab. A tab's state is JSON, the same the web app stores.
pub trait TabKind {
    /// The `kind` of its records.
    fn kind(&self) -> &'static str;

    /// The stored state in today's shape; `None` when it cannot be read, which resets it to
    /// [`TabKind::default_state`].
    fn parse(&self, stored: Json) -> Option<Json>;

    fn default_state(&self) -> Json;

    /// The state of a copy of `tab`. Runs while the tab store is borrowed: never read a tab store
    /// from here, take what is needed from `tab`.
    fn duplicate(&self, tab: &TabRecord) -> Json;

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString;

    fn icon(&self, tab: &TabRecord, cx: &App) -> TabIcon;

    /// True while the tab holds unsaved work, so that closing it asks first. Runs while the tab
    /// store is borrowed: never read a tab store from here.
    fn is_dirty(&self, _tab_id: &str, _cx: &App) -> bool {
        false
    }

    /// [`TabKind::is_dirty`] for a kind that can also tell from the record, before any view of it
    /// was built. Same borrow.
    fn is_dirty_tab(&self, tab: &TabRecord, cx: &App) -> bool {
        self.is_dirty(&tab.id, cx)
    }

    /// True when [`TabKind::confirm_close`] has a question of its own; the store never builds a
    /// question only to see whether there is one.
    fn has_close_question(&self) -> bool {
        false
    }

    /// The kind's own question for closing a dirty tab, `true` to close. `None` asks the generic
    /// discard question.
    fn confirm_close(&self, _tab_id: &str, _cx: &mut App) -> Option<Task<bool>> {
        None
    }

    /// [`TabKind::confirm_close`] with the record at hand.
    fn confirm_close_tab(&self, tab: &TabRecord, cx: &mut App) -> Option<Task<bool>> {
        self.confirm_close(&tab.id, cx)
    }

    /// Frees what the tab holds, after it closed. Runs once the store's update ended, so it may
    /// read tabs.
    fn drop_resources(&self, tab_id: &str, cx: &mut App);

    /// The module whose workspace holds this kind's tabs; `None` for a kind that lives in a
    /// repository workspace or the general one.
    fn module(&self) -> Option<&'static str> {
        None
    }

    /// False for a tab that is never saved: a live process, or a private one. Runs while the tab
    /// store is borrowed: never read a tab store from here.
    fn persisted(&self, _tab: &TabRecord) -> bool {
        true
    }

    /// A tab another window handed over, before it is listed or saved; `incognito` is what the
    /// sender said. Same borrow as `persisted`.
    fn received(&self, _tab_id: &str, _incognito: bool) {}

    /// The tab is private where it is: a move says so to the window that takes it.
    fn incognito(&self, _tab_id: &str, _cx: &App) -> bool {
        false
    }

    /// The token name of the colour on the tab's rail edge, when it has one.
    fn rail_colour(&self, _tab: &TabRecord, _cx: &App) -> Option<SharedString> {
        None
    }

    /// Observes what the other methods read outside the tab store, calling `redraw` on each
    /// change. Once per strip, which keeps the subscriptions.
    fn watch(&self, _redraw: Redraw, _cx: &mut App) -> Vec<Subscription> {
        Vec::new()
    }

    /// A small marker beside the title.
    fn badge(&self, _tab: &TabRecord, _cx: &App) -> Option<TabBadge> {
        None
    }

    /// Entries the kind adds to the tab's context menu.
    fn menu_extras(&self, _tab: &TabRecord, _cx: &App) -> Vec<MenuItem> {
        Vec::new()
    }

    /// One per app: sorts first and refuses close and move.
    fn pinned(&self) -> bool {
        false
    }

    /// Its view stays, hidden, from first activation until the tab closes.
    fn keep_mounted(&self) -> bool {
        false
    }
}

/// How to open a tab.
#[derive(Clone, Debug, Default)]
pub struct OpenTab {
    pub kind: String,
    pub connection_id: Option<String>,
    pub path: String,
    /// The state of a new tab. A reused one keeps its own.
    pub state: Json,
    pub workspace_id: Option<String>,
    /// Activates an open tab of the same kind, connection, path and workspace instead.
    pub reuse: bool,
    pub preview: bool,
    pub preview_cohort: bool,
    /// The tab the new one replaces in its place in the strip.
    pub replace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub id: String,
    pub reused: bool,
}

/// The tabs as other concerns use them.
pub trait TabAccess {
    fn find(&self, id: &str, cx: &App) -> Option<TabRecord>;

    /// The tabs of one workspace slot of window `window`, in strip order.
    fn list(&self, window: &str, workspace: &str, cx: &App) -> Vec<TabRecord>;

    fn active_id(&self, window: &str, workspace: &str, cx: &App) -> Option<String>;

    fn activate(&self, id: &str, cx: &mut App);

    /// Opens in window `window`; `None` when that window has no tab store.
    fn open(&self, window: &str, tab: OpenTab, cx: &mut App) -> Option<Opened>;
}

/// The app's tabs, set at boot.
#[derive(Clone)]
pub struct Tabs(pub Rc<dyn TabAccess>);

impl Global for Tabs {}
