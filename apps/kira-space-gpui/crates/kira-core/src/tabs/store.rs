//! The open tabs of one window, per workspace slot: order, active tab, preview cohort, closing
//! with one discard question, and the saves that keep them across a restart.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, EventEmitter, Global, Subscription, Task, WeakEntity};
use kira_backend::{Call, CallError};
use kira_query::{client, hub};
use kira_wire::Json;
use kira_wire::bridge::{self, TabsListArgs, TabsSaveArgs};
use kira_wire::model::TabRecord;

use super::repo::Reveal;
use super::save::{Saves, Snapshot};
use super::selection::TabSelection;
use super::window_move::TabWindowMove;
use super::{OpenTab, Opened, TabKind};
use crate::behaviour::reorder::move_block;
use crate::ids::new_op_uuid;
use crate::log;
use crate::timer::Debounce;
use crate::windows::{Done, FlushBarriers, FlushHandle, WindowIdentity};
use crate::workspace::{FILES_WORKSPACE, GENERAL_WORKSPACE};

/// How long a changed tab state waits for another before it is saved.
pub const SAVE_DELAY: Duration = Duration::from_millis(1000);

/// Slots that exist from the start, even without a tab.
const SEEDED: [&str; 2] = ["studio", "api"];

type Kinds = BTreeMap<String, Rc<dyn TabKind>>;

/// The question closing dirty tabs asks, for the app to show.
pub trait DiscardPrompt {
    /// Asks whether to discard the unsaved work of `count` tabs; `true` discards.
    fn confirm(&self, count: usize, cx: &mut App) -> Task<bool>;
}

/// The discard question, set at boot. Without it closing a dirty tab is declined.
#[derive(Clone)]
pub struct Discard(pub Rc<dyn DiscardPrompt>);

impl Global for Discard {}

/// Every window's store.
#[derive(Default)]
struct Stores(Vec<WeakEntity<TabsStore>>);

impl Global for Stores {}

/// Whether any window holds the tab. After a move the source's cleanup must leave what is keyed
/// by tab id alone: the receiver may have taken the tab already.
pub fn held_anywhere(tab_id: &str, cx: &App) -> bool {
    cx.try_global::<Stores>().is_some_and(|stores| {
        stores
            .0
            .iter()
            .filter_map(WeakEntity::upgrade)
            .any(|store| store.read(cx).tab(tab_id).is_some())
    })
}

/// Saves now in every window holding the tab, for a change to what of it persists.
pub fn save_holding(tab_id: &str, cx: &mut App) {
    let holding: Vec<Entity<TabsStore>> =
        cx.try_global::<Stores>().map_or_else(Vec::new, |stores| {
            stores
                .0
                .iter()
                .filter_map(WeakEntity::upgrade)
                .filter(|store| store.read(cx).tab(tab_id).is_some())
                .collect()
        });
    for store in holding {
        store.update(cx, TabsStore::save_now);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabsEvent {
    /// The saved tabs were read and parsed.
    Hydrated,
    /// Created, duplicated, received or reused; the view shows it.
    Opened {
        id: String,
        reused: bool,
    },
    Closed {
        id: String,
    },
    Duplicated {
        source: String,
        copy: String,
    },
    Received {
        id: String,
        incognito: bool,
    },
    /// An editor should move its cursor.
    Reveal {
        id: String,
        reveal: super::repo::Reveal,
    },
}

pub struct TabsStore {
    window: WindowIdentity,
    kinds: Kinds,
    tabs: Vec<TabRecord>,
    active: BTreeMap<String, Option<String>>,
    preview: BTreeMap<String, Vec<String>>,
    saves: Saves,
    debounce: Debounce<Self>,
    selection: TabSelection,
    /// Reveals no view has taken yet: a tab's view may not exist when its file opens.
    pub(crate) reveals: BTreeMap<String, Reveal>,
    mover: Option<Entity<TabWindowMove>>,
    /// The saved tabs were read. Until then nothing is saved: a save would replace the stored
    /// list with the few tabs opened since.
    hydrated: bool,
    _flush: FlushHandle,
    /// A new backend has not heard of a save the old one failed.
    _resync: Subscription,
}

impl EventEmitter<TabsEvent> for TabsStore {}

/// A tab's slot: its workspace, else its kind's module, else the general one. The files window has
/// one slot.
fn key_for(files: bool, kinds: &Kinds, kind: &str, workspace_id: Option<&str>) -> String {
    if files {
        return FILES_WORKSPACE.to_owned();
    }
    workspace_id
        .map(str::to_owned)
        .or_else(|| kinds.get(kind).and_then(|k| k.module()).map(str::to_owned))
        .unwrap_or_else(|| GENERAL_WORKSPACE.to_owned())
}

/// Closes, in every window, the tabs of connections no longer listed. Their stored rows went with
/// the connection, so a held one would make every later save fail.
pub fn drop_unlisted_connections(listed: &BTreeSet<&str>, cx: &mut App) {
    let stores: Vec<Entity<TabsStore>> = cx.try_global::<Stores>().map_or_else(Vec::new, |s| {
        s.0.iter().filter_map(WeakEntity::upgrade).collect()
    });
    for store in stores {
        store.update(cx, |store, cx| {
            let ids: Vec<String> = store
                .tabs
                .iter()
                .filter(|t| {
                    t.connection_id
                        .as_deref()
                        .is_some_and(|id| !listed.contains(id))
                })
                .map(|t| t.id.clone())
                .collect();
            store.drop_tabs(&ids, cx);
        });
    }
}

impl TabsStore {
    /// `kinds` are the kinds the window knows; a stored tab of another kind is kept as it is.
    pub fn new(
        window: WindowIdentity,
        kinds: Vec<Rc<dyn TabKind>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let weak = cx.weak_entity();
        let stores = &mut cx.default_global::<Stores>().0;
        stores.retain(|store| store.upgrade().is_some());
        stores.push(weak.clone());
        let resync = {
            let weak = weak.clone();
            hub::on_resync(cx, move |cx| {
                weak.update(cx, |store: &mut Self, cx| store.save_if_changed(cx))
                    .ok();
            })
        };
        let flush = FlushBarriers::add(
            &window.key,
            move |cx| {
                let flushed = weak.update(cx, |store, cx| store.flush_pending(cx));
                Box::pin(async move {
                    if let Ok(done) = flushed {
                        done.await;
                    }
                })
            },
            cx,
        );
        let mut active = BTreeMap::new();
        for key in SEEDED {
            active.insert(key.to_owned(), None);
        }
        Self {
            window,
            kinds: kinds
                .into_iter()
                .map(|kind| (kind.kind().to_owned(), kind))
                .collect(),
            tabs: Vec::new(),
            active,
            preview: BTreeMap::new(),
            saves: Saves::default(),
            debounce: Debounce::new(SAVE_DELAY),
            selection: TabSelection::default(),
            reveals: BTreeMap::new(),
            mover: None,
            hydrated: false,
            _flush: flush,
            _resync: resync,
        }
    }

    pub fn window(&self) -> &WindowIdentity {
        &self.window
    }

    pub fn tabs(&self) -> &[TabRecord] {
        &self.tabs
    }

    pub fn tab(&self, id: &str) -> Option<&TabRecord> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub(super) fn push_tab(&mut self, tab: TabRecord) {
        self.tabs.push(tab);
    }

    /// Every registered kind.
    pub fn kinds(&self) -> Vec<Rc<dyn TabKind>> {
        self.kinds.values().cloned().collect()
    }

    pub fn kind(&self, kind: &str) -> Option<&Rc<dyn TabKind>> {
        self.kinds.get(kind)
    }

    pub fn selection(&self) -> &TabSelection {
        &self.selection
    }

    pub fn selection_mut(&mut self) -> &mut TabSelection {
        &mut self.selection
    }

    pub fn active_id(&self, key: &str) -> Option<&str> {
        self.active.get(key)?.as_deref()
    }

    pub fn preview_ids(&self, key: &str) -> &[String] {
        self.preview.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn is_preview(&self, id: &str) -> bool {
        self.tab(id)
            .is_some_and(|tab| self.preview_ids(&self.key_of(tab)).iter().any(|x| x == id))
    }

    fn pinned(&self, kind: &str) -> bool {
        self.kinds.get(kind).is_some_and(|k| k.pinned())
    }

    /// The slot of `tab`.
    pub fn key_of(&self, tab: &TabRecord) -> String {
        self.key_for(&tab.kind, tab.workspace_id.as_deref())
    }

    pub fn key_for(&self, kind: &str, workspace_id: Option<&str>) -> String {
        key_for(
            self.window.is_files_window(),
            &self.kinds,
            kind,
            workspace_id,
        )
    }

    /// Every tab of slot `key`: pinned kinds first, then the rest, each in strip order.
    pub fn tabs_for_workspace(&self, key: &str) -> Vec<&TabRecord> {
        let (pinned, rest): (Vec<_>, Vec<_>) = self
            .tabs
            .iter()
            .filter(|t| self.key_of(t) == key)
            .partition(|t| self.pinned(&t.kind));
        pinned.into_iter().chain(rest).collect()
    }

    // --- restore ---

    /// Reads the saved tabs of the window. A failure leaves the store unhydrated and unsaving; the
    /// boot step reports it.
    pub fn hydrate(&mut self, cx: &mut Context<Self>) -> Task<Result<(), CallError>> {
        let call = client::call(
            bridge::TABS_SERVICE_LIST,
            (TabsListArgs {
                window_key: self.window.key.clone(),
            },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let raw = call.await?;
            this.update(cx, |store, cx| store.apply_listed(raw, cx))
                .ok();
            Ok(())
        })
    }

    /// Takes the saved tabs. A row whose state does not parse resets to its kind's default.
    pub fn apply_listed(&mut self, raw: Vec<TabRecord>, cx: &mut Context<Self>) {
        self.hydrated = true;
        self.tabs = raw
            .into_iter()
            .map(|mut tab| {
                if let Some(kind) = self.kinds.get(&tab.kind) {
                    tab.state = kind
                        .parse(tab.state.clone())
                        .unwrap_or_else(|| kind.default_state());
                }
                tab
            })
            .collect();
        let mut keys: BTreeSet<String> = SEEDED.iter().map(|k| (*k).to_owned()).collect();
        keys.extend(self.tabs.iter().map(|t| self.key_of(t)));
        for key in keys {
            let own: Vec<usize> = (0..self.tabs.len())
                .filter(|i| self.key_of(&self.tabs[*i]) == key)
                .collect();
            let chosen = own
                .iter()
                .find(|i| self.tabs[**i].active)
                .or_else(|| own.first())
                .copied();
            let chosen_id = chosen.map(|i| self.tabs[i].id.clone());
            // No restored tab was active: mark one, or the strip highlights nothing while the
            // view shows it.
            if chosen.is_some_and(|i| !self.tabs[i].active) {
                for i in &own {
                    self.tabs[*i].active = Some(&self.tabs[*i].id) == chosen_id.as_ref();
                }
            }
            self.active.insert(key, chosen_id);
        }
        cx.emit(TabsEvent::Hydrated);
        cx.notify();
    }

    // --- open ---

    fn set_active(&mut self, id: &str, key: &str) {
        let files = self.window.is_files_window();
        for tab in &mut self.tabs {
            if key_for(files, &self.kinds, &tab.kind, tab.workspace_id.as_deref()) == key {
                tab.active = tab.id == id;
            }
        }
        self.active.insert(key.to_owned(), Some(id.to_owned()));
    }

    pub fn remove_from_preview_cohort(&mut self, key: &str, id: &str) {
        if let Some(cohort) = self.preview.get_mut(key) {
            cohort.retain(|x| x != id);
        }
    }

    /// Closes every member of the slot's cohort but `keep`, which becomes its only member.
    pub fn evict_preview_cohort(&mut self, key: &str, keep: Option<&str>, cx: &mut Context<Self>) {
        let cohort = self.preview.get(key).cloned().unwrap_or_default();
        for id in cohort {
            if Some(id.as_str()) != keep {
                self.close_internal(&id, cx);
            }
        }
        self.preview.insert(
            key.to_owned(),
            keep.map(|id| vec![id.to_owned()]).unwrap_or_default(),
        );
    }

    fn reuse_existing(
        &mut self,
        req: &OpenTab,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Option<Opened> {
        if !req.reuse {
            return None;
        }
        let existing = self
            .tabs
            .iter()
            .find(|t| {
                t.kind == req.kind
                    && t.connection_id == req.connection_id
                    && t.path == req.path
                    && t.workspace_id == req.workspace_id
            })?
            .id
            .clone();
        self.activate(&existing, cx);
        if !req.preview {
            self.remove_from_preview_cohort(key, &existing);
        }
        cx.emit(TabsEvent::Opened {
            id: existing.clone(),
            reused: true,
        });
        Some(Opened {
            id: existing,
            reused: true,
        })
    }

    fn insert_new(&mut self, record: TabRecord, key: &str, req: &OpenTab, cx: &mut Context<Self>) {
        let id = record.id.clone();
        if req.preview && req.preview_cohort {
            self.tabs.push(record);
            self.preview.entry(key.to_owned()).or_default().push(id);
            return;
        }
        if !req.preview {
            self.tabs.push(record);
            return;
        }
        let evicted = self.preview_ids(key).first().cloned();
        if let Some(first) = evicted {
            let at = self
                .tabs
                .iter()
                .position(|t| t.id == first)
                .unwrap_or(self.tabs.len());
            self.tabs.insert(at, record);
            self.evict_preview_cohort(key, None, cx);
        } else {
            self.tabs.push(record);
        }
        self.preview.insert(key.to_owned(), vec![id]);
    }

    /// Opens a tab, or with `reuse` activates the open one of the same kind, connection, path and
    /// workspace. A new tab is the active one of its slot.
    pub fn open(&mut self, req: OpenTab, cx: &mut Context<Self>) -> Opened {
        let key = self.key_for(&req.kind, req.workspace_id.as_deref());
        if let Some(reused) = self.reuse_existing(&req, &key, cx) {
            return reused;
        }
        let id = new_op_uuid();
        let state = match (&req.state, self.kinds.get(&req.kind)) {
            (Json::Null, Some(kind)) => kind.default_state(),
            _ => req.state.clone(),
        };
        let record = TabRecord {
            id: id.clone(),
            connection_id: req.connection_id.clone(),
            path: req.path.clone(),
            kind: req.kind.clone(),
            state,
            order: i64::try_from(self.tabs.len()).unwrap_or(i64::MAX),
            active: true,
            workspace_id: req.workspace_id.clone(),
        };
        let replace_at = req
            .replace
            .as_ref()
            .and_then(|old| self.tabs.iter().position(|t| &t.id == old));
        match (replace_at, &req.replace) {
            (Some(at), Some(old)) => {
                self.tabs.insert(at + 1, record);
                self.close_internal(old, cx);
            }
            _ => self.insert_new(record, &key, &req, cx),
        }
        self.set_active(&id, &key);
        cx.emit(TabsEvent::Opened {
            id: id.clone(),
            reused: false,
        });
        self.save_now(cx);
        cx.notify();
        Opened { id, reused: false }
    }

    /// A copy of a tab with its kind's duplicate state. A pinned tab is never copied: its own id
    /// comes back.
    pub fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) -> String {
        let Some(source) = self.tab(id).cloned() else {
            return id.to_owned();
        };
        if self.pinned(&source.kind) {
            return id.to_owned();
        }
        let state = self
            .kinds
            .get(&source.kind)
            .map_or(Json::Null, |kind| kind.duplicate(&source));
        let copy = TabRecord {
            id: new_op_uuid(),
            state,
            order: i64::try_from(self.tabs.len()).unwrap_or(i64::MAX),
            active: true,
            ..source.clone()
        };
        let copy_id = copy.id.clone();
        self.tabs.push(copy);
        let key = self.key_of(&source);
        self.set_active(&copy_id, &key);
        cx.emit(TabsEvent::Duplicated {
            source: source.id,
            copy: copy_id.clone(),
        });
        cx.emit(TabsEvent::Opened {
            id: copy_id.clone(),
            reused: false,
        });
        self.save_now(cx);
        cx.notify();
        copy_id
    }

    // --- close ---

    /// Frees what a tab holds: every kind's resources, the registered runtime cleanups and the
    /// view state kept for it. Runs once the current update ended, so the hooks may read tabs.
    pub fn drop_all_pages(&self, id: &str, cx: &mut App) {
        let kinds: Vec<_> = self.kinds.values().cloned().collect();
        let id = id.to_owned();
        cx.defer(move |cx| {
            if held_anywhere(&id, cx) {
                return;
            }
            for kind in kinds {
                kind.drop_resources(&id, cx);
            }
            super::runtime::TabRuntime::cleanup(&id, cx);
        });
    }

    fn close_internal(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if self.pinned(&self.tabs[index].kind) {
            return;
        }
        let key = self.key_of(&self.tabs[index]);
        let was_active = self.tabs[index].active;
        let before = self
            .tabs
            .iter()
            .filter(|t| self.key_of(t) == key)
            .position(|t| t.id == id)
            .unwrap_or(0);
        self.tabs.remove(index);
        self.reveals.remove(id);
        self.drop_all_pages(id, cx);
        cx.emit(TabsEvent::Closed { id: id.to_owned() });
        self.remove_from_preview_cohort(&key, id);
        if was_active {
            let own: Vec<usize> = (0..self.tabs.len())
                .filter(|i| self.key_of(&self.tabs[*i]) == key)
                .collect();
            match own.get(before.min(own.len().saturating_sub(1))) {
                Some(next) => {
                    self.tabs[*next].active = true;
                    let next_id = self.tabs[*next].id.clone();
                    self.active.insert(key, Some(next_id));
                }
                None => {
                    self.active.insert(key, None);
                }
            }
        }
        cx.notify();
    }

    fn dirty_among(&self, ids: &BTreeSet<String>, cx: &App) -> BTreeSet<String> {
        self.tabs
            .iter()
            .filter(|t| ids.contains(&t.id))
            .filter(|t| {
                self.kinds
                    .get(&t.kind)
                    .is_some_and(|k| k.is_dirty_tab(t, cx))
            })
            .map(|t| t.id.clone())
            .collect()
    }

    /// Asks once for all the dirty tabs among `ids`: a kind with its own question asks it, one
    /// tab at a time in strip order; the rest share one discard question. Any decline answers no.
    fn confirm_closes(&self, ids: &BTreeSet<String>, cx: &mut Context<Self>) -> Task<bool> {
        let mut own: Vec<(TabRecord, Rc<dyn TabKind>)> = Vec::new();
        let mut generic = 0;
        for tab in self.tabs.iter().filter(|t| ids.contains(&t.id)) {
            let Some(kind) = self.kinds.get(&tab.kind) else {
                continue;
            };
            if !kind.is_dirty_tab(tab, cx) {
                continue;
            }
            if kind.has_close_question() {
                own.push((tab.clone(), kind.clone()));
            } else {
                generic += 1;
            }
        }
        cx.spawn(async move |_, cx| {
            let mut generic = generic;
            for (tab, kind) in own {
                match cx.update(|cx| kind.confirm_close_tab(&tab, cx)) {
                    Some(task) => {
                        if !task.await {
                            return false;
                        }
                    }
                    // No question of its own after all: never consent for the user.
                    None => generic += 1,
                }
            }
            if generic == 0 {
                return true;
            }
            let prompt = cx.update(|cx| {
                cx.try_global::<Discard>()
                    .cloned()
                    .map(|discard| discard.0.confirm(generic, cx))
            });
            match prompt {
                Some(task) => task.await,
                None => false,
            }
        })
    }

    /// Closes `asked` through `finish` once the user agreed to discard what is dirty among them.
    /// Tabs that became dirty while the question was open stay.
    fn close_after_asking(
        &mut self,
        asked: BTreeSet<String>,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, BTreeSet<String>, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        let dirty_at_ask = self.dirty_among(&asked, cx);
        if dirty_at_ask.is_empty() {
            finish(self, asked, cx);
            return Task::ready(());
        }
        let answer = self.confirm_closes(&asked, cx);
        cx.spawn(async move |this, cx| {
            if !answer.await {
                return;
            }
            this.update(cx, |store, cx| {
                let dirty_now = store.dirty_among(&asked, cx);
                let ids = asked
                    .iter()
                    .filter(|id| store.tab(id).is_some())
                    .filter(|id| !dirty_now.contains(*id) || dirty_at_ask.contains(*id))
                    .cloned()
                    .collect();
                finish(store, ids, cx);
            })
            .ok();
        })
    }

    /// Closes one tab. Asks first when it holds unsaved work; a decline closes nothing.
    pub fn close_tab(&mut self, id: &str, cx: &mut Context<Self>) -> Task<()> {
        let id = id.to_owned();
        let asked = BTreeSet::from([id.clone()]);
        self.close_after_asking(asked, cx, move |store, ids, cx| {
            if ids.contains(&id) {
                store.close_internal(&id, cx);
                store.save_now(cx);
            }
        })
    }

    /// Closes without asking: a deleted connection's tabs.
    pub fn drop_tabs(&mut self, ids: &[String], cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.close_internal(id, cx);
        }
        self.save_now(cx);
    }

    /// Closes several tabs with one question; pinned and unknown ids are skipped.
    pub fn close_tabs(&mut self, ids: &[String], cx: &mut Context<Self>) -> Task<()> {
        let asked: BTreeSet<String> = self
            .tabs
            .iter()
            .filter(|t| ids.contains(&t.id) && !self.pinned(&t.kind))
            .map(|t| t.id.clone())
            .collect();
        if asked.is_empty() {
            return Task::ready(());
        }
        self.close_after_asking(asked, cx, |store, ids, cx| {
            let ids: Vec<String> = ids.into_iter().collect();
            store.drop_tabs(&ids, cx);
        })
    }

    fn remove_batch(
        &mut self,
        ids: &BTreeSet<String>,
        cohort_key: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        for id in ids {
            self.reveals.remove(id);
            self.drop_all_pages(id, cx);
            cx.emit(TabsEvent::Closed { id: id.clone() });
            if let Some(key) = cohort_key {
                self.remove_from_preview_cohort(key, id);
            }
        }
        self.tabs.retain(|t| !ids.contains(&t.id));
    }

    fn others_of(&self, id: &str) -> BTreeSet<String> {
        let Some(keep) = self.tab(id) else {
            return BTreeSet::new();
        };
        let key = self.key_of(keep);
        self.tabs
            .iter()
            .filter(|t| t.id != id && self.key_of(t) == key && !self.pinned(&t.kind))
            .map(|t| t.id.clone())
            .collect()
    }

    fn right_of(&self, id: &str) -> BTreeSet<String> {
        let Some(target) = self.tab(id) else {
            return BTreeSet::new();
        };
        let own = self.tabs_for_workspace(&self.key_of(target));
        let at = own.iter().position(|t| t.id == id).map_or(0, |i| i + 1);
        own[at.min(own.len())..]
            .iter()
            .filter(|t| !self.pinned(&t.kind))
            .map(|t| t.id.clone())
            .collect()
    }

    fn all_of(&self, key: &str) -> BTreeSet<String> {
        self.tabs
            .iter()
            .filter(|t| self.key_of(t) == key && !self.pinned(&t.kind))
            .map(|t| t.id.clone())
            .collect()
    }

    /// Closes every other tab of the slot but the pinned ones.
    pub fn close_others(&mut self, id: &str, cx: &mut Context<Self>) -> Task<()> {
        let keep = id.to_owned();
        let asked = self.others_of(id);
        self.close_after_asking(asked, cx, move |store, ids, cx| {
            let Some(key) = store.tab(&keep).map(|t| store.key_of(t)) else {
                return;
            };
            store.remove_batch(&ids, Some(&key), cx);
            // Setting the active tab clears a surviving pinned tab's flag too.
            store.set_active(&keep, &key);
            store.save_now(cx);
            cx.notify();
        })
    }

    /// Closes the tabs after `id` in its slot but the pinned ones.
    pub fn close_to_the_right(&mut self, id: &str, cx: &mut Context<Self>) -> Task<()> {
        let target = id.to_owned();
        let asked = self.right_of(id);
        self.close_after_asking(asked, cx, move |store, ids, cx| {
            let Some(key) = store.tab(&target).map(|t| store.key_of(t)) else {
                return;
            };
            store.remove_batch(&ids, Some(&key), cx);
            let any_active = store
                .tabs
                .iter()
                .any(|t| store.key_of(t) == key && t.active);
            if !any_active {
                store.set_active(&target, &key);
            }
            store.save_now(cx);
            cx.notify();
        })
    }

    /// Closes every tab of the slot but the pinned ones.
    pub fn close_all(&mut self, key: &str, cx: &mut Context<Self>) -> Task<()> {
        let key = key.to_owned();
        let asked = self.all_of(&key);
        self.close_after_asking(asked, cx, move |store, ids, cx| {
            store.remove_batch(&ids, None, cx);
            store.preview.insert(key.clone(), Vec::new());
            let first = store
                .tabs
                .iter()
                .find(|t| store.key_of(t) == key)
                .map(|t| t.id.clone());
            let any_active = store
                .tabs
                .iter()
                .any(|t| store.key_of(t) == key && t.active);
            match first {
                None => {
                    store.active.insert(key.clone(), None);
                }
                Some(first) if !any_active => store.set_active(&first, &key),
                Some(_) => {}
            }
            store.save_now(cx);
            cx.notify();
        })
    }

    /// Closes every tab of a slot, pinned ones included: discarding a workspace is not closing a
    /// tab.
    pub fn close_workspace_tabs(&mut self, key: &str, cx: &mut Context<Self>) {
        let ids: BTreeSet<String> = self
            .tabs
            .iter()
            .filter(|t| self.key_of(t) == key)
            .map(|t| t.id.clone())
            .collect();
        self.remove_batch(&ids, None, cx);
        self.active.remove(key);
        self.preview.remove(key);
        self.save_now(cx);
        cx.notify();
    }

    /// The question closing `ids` asks, when any holds unsaved work; `false` means keep them.
    pub fn confirm_release(&mut self, ids: &[String], cx: &mut Context<Self>) -> Task<bool> {
        let asked: BTreeSet<String> = ids.iter().cloned().collect();
        if self.dirty_among(&asked, cx).is_empty() {
            return Task::ready(true);
        }
        self.confirm_closes(&asked, cx)
    }

    // --- activate and order ---

    pub fn activate(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(key) = self.tab(id).map(|t| self.key_of(t)) else {
            return;
        };
        self.set_active(id, &key);
        self.save_now(cx);
        cx.notify();
    }

    pub fn move_tab(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let (Some(from_at), Some(to_at)) = (
            self.tabs.iter().position(|t| t.id == from),
            self.tabs.iter().position(|t| t.id == to),
        ) else {
            return;
        };
        if self.pinned(&self.tabs[from_at].kind) || self.pinned(&self.tabs[to_at].kind) {
            return;
        }
        let key = self.key_of(&self.tabs[from_at]);
        self.remove_from_preview_cohort(&key, from);
        let moved = self.tabs.remove(from_at);
        self.tabs.insert(to_at, moved);
        self.save_now(cx);
        cx.notify();
    }

    /// Moves `ids` as one block, strip order kept, to `to`'s place.
    pub fn move_tabs(&mut self, ids: &[String], to: &str, cx: &mut Context<Self>) {
        let Some(target) = self.tab(to) else { return };
        if self.pinned(&target.kind) {
            return;
        }
        let key = self.key_of(target);
        let moving: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| ids.contains(&t.id) && self.key_of(t) == key && !self.pinned(&t.kind))
            .map(|t| t.id.clone())
            .collect();
        if moving.is_empty() {
            return;
        }
        let order = move_block(
            &self.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
            &moving,
            to,
        );
        for id in &moving {
            self.remove_from_preview_cohort(&key, id);
        }
        let mut by_id: BTreeMap<String, TabRecord> =
            self.tabs.drain(..).map(|t| (t.id.clone(), t)).collect();
        self.tabs = order.iter().filter_map(|id| by_id.remove(id)).collect();
        self.save_now(cx);
        cx.notify();
    }

    /// Activates the next or previous tab of the slot, wrapping.
    pub fn step_tab(&mut self, key: &str, delta: i64, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .tabs_for_workspace(key)
            .iter()
            .map(|t| t.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        let at = self
            .active_id(key)
            .and_then(|active| ids.iter().position(|id| id == active))
            .map_or(-1, |i| i64::try_from(i).unwrap_or(-1));
        let len = i64::try_from(ids.len()).unwrap_or(1);
        let next = usize::try_from((at + delta).rem_euclid(len)).unwrap_or(0);
        self.activate(&ids[next], cx);
    }

    /// A preview tab becomes a permanent one.
    pub fn promote(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(key) = self.tab(id).map(|t| self.key_of(t)) else {
            return;
        };
        if !self.preview_ids(&key).iter().any(|x| x == id) {
            return;
        }
        self.remove_from_preview_cohort(&key, id);
        self.save_now(cx);
        cx.notify();
    }

    /// Merges the fields of `patch` into a tab's state. With `skip_unchanged` a patch that changes
    /// nothing saves nothing. A tab of another kind is left alone.
    pub fn patch_tab_state(
        &mut self,
        id: &str,
        kind: &str,
        patch: &Json,
        skip_unchanged: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && t.kind == kind) else {
            return;
        };
        let (Some(state), Some(patch)) = (tab.state.as_object_mut(), patch.as_object()) else {
            return;
        };
        if skip_unchanged
            && patch
                .iter()
                .all(|(key, value)| state.get(key) == Some(value))
        {
            return;
        }
        for (key, value) in patch {
            state.insert(key.clone(), value.clone());
        }
        self.debounce
            .call(cx, |store, cx| store.save_if_changed(cx));
        cx.notify();
    }

    // --- moves between windows ---

    /// The window's move controller; the files window and unit tests may have none.
    pub fn mover(&self) -> Option<&Entity<TabWindowMove>> {
        self.mover.as_ref()
    }

    pub fn set_mover(&mut self, mover: Entity<TabWindowMove>) {
        self.mover = Some(mover);
    }

    /// The stored record of a tab, as another window receives it.
    pub fn serialize_tab(&self, id: &str) -> Option<TabRecord> {
        self.tab(id).cloned()
    }

    /// Adds a tab another window handed over, last. An open tab of that id is only activated.
    pub fn receive_tab(
        &mut self,
        raw: TabRecord,
        incognito: bool,
        activate: bool,
        cx: &mut Context<Self>,
    ) -> TabRecord {
        if let Some(existing) = self.tab(&raw.id).cloned() {
            if activate {
                self.activate(&existing.id, cx);
            }
            return existing;
        }
        let state = match self.kinds.get(&raw.kind) {
            Some(kind) => kind
                .parse(raw.state.clone())
                .unwrap_or_else(|| kind.default_state()),
            None => raw.state.clone(),
        };
        if let Some(kind) = self.kinds.get(&raw.kind) {
            kind.received(&raw.id, incognito);
        }
        let record = TabRecord {
            state,
            order: i64::try_from(self.tabs.len()).unwrap_or(i64::MAX),
            active: false,
            ..raw
        };
        let id = record.id.clone();
        let key = self.key_of(&record);
        self.tabs.push(record);
        cx.emit(TabsEvent::Received {
            id: id.clone(),
            incognito,
        });
        if activate {
            self.set_active(&id, &key);
        }
        cx.emit(TabsEvent::Opened {
            id: id.clone(),
            reused: true,
        });
        self.save_now(cx);
        cx.notify();
        self.tab(&id).cloned().unwrap_or_default()
    }

    // --- save ---

    fn snapshot(&self) -> Snapshot {
        let (mut tabs, mut private) = (Vec::new(), Vec::new());
        for tab in &self.tabs {
            if self.kinds.get(&tab.kind).is_none_or(|k| k.persisted(tab)) {
                tabs.push(tab.clone());
            } else {
                private.push(tab.id.clone());
            }
        }
        Snapshot::of(tabs, private)
    }

    fn enqueue_save(&mut self, cx: &mut Context<Self>) -> Done {
        if !self.hydrated {
            return Done::ended();
        }
        let (done, start) = self.saves.queue(self.snapshot());
        if start {
            cx.spawn(async move |this, cx| {
                loop {
                    let Ok(step) = this.update(cx, |store, cx| store.next_save(cx)) else {
                        return;
                    };
                    let Some((snapshot, batch, call)) = step else {
                        return;
                    };
                    let saved = match call.await {
                        Ok(()) => true,
                        Err(error) => {
                            log::error("tabs", "save failed", Some(&error));
                            false
                        }
                    };
                    let Ok(go) =
                        this.update(cx, |store, _| store.saves.settle(snapshot, saved, batch))
                    else {
                        return;
                    };
                    if !go {
                        return;
                    }
                }
            })
            .detach();
        }
        done
    }

    fn next_save(&mut self, cx: &mut Context<Self>) -> Option<(Snapshot, Vec<Done>, Call<()>)> {
        let (snapshot, batch) = self.saves.take()?;
        let tabs = snapshot.tabs.clone();
        let private_ids = snapshot.private_ids.clone();
        let call = client::call(
            bridge::TABS_SERVICE_SAVE,
            (TabsSaveArgs {
                window_key: self.window.key.clone(),
                tabs,
                private_ids,
            },),
            cx,
        );
        Some((snapshot, batch, call))
    }

    fn save_if_changed(&mut self, cx: &mut Context<Self>) {
        drop(self.enqueue_save(cx));
    }

    /// Saves now, without waiting for the quiet moment.
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.debounce.cancel();
        self.save_if_changed(cx);
    }

    /// Cancels the quiet moment and saves; ends once every queued save settled. A tab move waits
    /// for it so that no save names a tab it gave away.
    pub fn flush_pending(&mut self, cx: &mut Context<Self>) -> Done {
        self.debounce.cancel();
        self.enqueue_save(cx)
    }
}
