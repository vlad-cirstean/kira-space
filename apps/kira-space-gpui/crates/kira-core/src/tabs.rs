//! Open tabs: the kinds they come in, and how other concerns reach them.

pub mod access;
pub mod kinds;
pub mod repo;
pub mod runtime;
pub mod save;
pub mod selection;
pub mod state;
pub mod store;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui::{App, Global, SharedString, Task};
use kira_wire::Json;
use kira_wire::model::TabRecord;

/// What a tab shows as its icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabIcon {
    /// A codicon name.
    Named(SharedString),
    /// The file whose icon it is.
    File(SharedString),
}

/// One kind of tab. A tab's state is JSON, the same the web app stores.
pub trait TabKind {
    /// The `kind` of its records.
    fn kind(&self) -> &'static str;

    /// The stored state in today's shape; `None` when it cannot be read, which resets it to
    /// [`TabKind::default_state`].
    fn parse(&self, stored: Json) -> Option<Json>;

    fn default_state(&self) -> Json;

    /// The state of a copy of `tab`.
    fn duplicate(&self, tab: &TabRecord) -> Json;

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString;

    fn icon(&self, tab: &TabRecord, cx: &App) -> TabIcon;

    /// True while the tab holds unsaved work, so that closing it asks first.
    fn is_dirty(&self, _tab_id: &str, _cx: &App) -> bool {
        false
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

    /// Frees what the tab holds, after it closed.
    fn drop_resources(&self, tab_id: &str, cx: &mut App);

    /// The module whose workspace holds this kind's tabs; `None` for a kind that lives in a
    /// repository workspace or the general one.
    fn module(&self) -> Option<&'static str> {
        None
    }

    /// False for a kind whose content is a live process: its tabs are never saved.
    fn persisted(&self) -> bool {
        true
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

    /// The tabs of one workspace slot, in strip order.
    fn list(&self, workspace: &str, cx: &App) -> Vec<TabRecord>;

    fn active_id(&self, workspace: &str, cx: &App) -> Option<String>;

    fn activate(&self, id: &str, cx: &mut App);

    fn open(&self, tab: OpenTab, cx: &mut App) -> Opened;
}

/// The app's tabs, set at boot.
#[derive(Clone)]
pub struct Tabs(pub Rc<dyn TabAccess>);

impl Global for Tabs {}
