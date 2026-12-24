//! The Collections panel: header, search, the strips and the tree.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels, Point, Render,
    SharedString, Styled as _, Subscription, Task, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::context_menu::{MenuItem, run_shortcut};
use kira_core::mode::ModeStore;
use kira_core::persisted::Persisted;
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId, chord};
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::overlays::{OverlayRegistry, open_menu};
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::Keep;
use kira_query::error::error_text;
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::api::order::{
    Edge, Picked, RowKind, Target, Zone, collection_order_for, placement_for, topmost, zone_for,
};
use kira_studio::api::tree::{Row, Selection, rows};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, disclosure, empty_state};
use kira_ui::forms::{InlineEdit, search_field};
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::mark::mark;
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::panel;
use kira_ui::style::Density;
use kira_ui::timer::Debounce;
use kira_ui::tokens::lengths;
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_LIST, CollectionSummary, CollectionsMoveItemsArgs, CollectionsTree,
    ImportResult,
};
use kira_wire::channels::MENU_IMPORT_POSTMAN;
use kira_wire::model::CollectionItem;

use crate::environments::ConfigProblems;
use crate::menu::{self, Ctx};
use crate::row::{self, DraggedRows, RowView};
use crate::{report, tabs};

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);
const EXPANDED_KEY: &str = "kira.api.expanded";

enum Dragging {
    Items(Vec<String>),
    Collections(Vec<String>),
}

enum DropAction {
    Move(CollectionsMoveItemsArgs),
    Reorder(Vec<String>),
}

/// Where the dragged set would land.
struct Drop {
    key: String,
    zone: Zone,
    action: DropAction,
}

struct Drag {
    rows: Dragging,
    /// The row under the pointer.
    hover: Option<String>,
    drop: Option<Drop>,
}

/// Holds the tree query's observer, so a new tree is told apart from any other redraw.
struct TreeWatch {
    _subscription: Option<Subscription>,
}

pub(crate) struct CollectionsPanel {
    pub(crate) tabs: Entity<TabsStore>,
    mode: Entity<ModeStore>,
    window: AnyWindowHandle,
    search: Entity<InputState>,
    problems: Entity<ConfigProblems>,
    show_search: bool,
    debounce: Debounce<Self>,
    /// Lower-cased and trimmed.
    query: String,
    tree: Option<Query<CollectionsTree>>,
    expanded: BTreeSet<String>,
    pub(crate) selection: Selection,
    renaming: Option<(String, Option<Entity<InlineEdit>>)>,
    rows: Rc<Vec<Row>>,
    list_rows: Vec<ListRow>,
    /// The tree, the expansion or the query changed since `rows` was built.
    stale: bool,
    _watch: Entity<TreeWatch>,
    list: ListHandle,
    /// The selection's focus as the list last heard it.
    listed_focus: Option<String>,
    section_open: bool,
    drag: Option<Drag>,
    pub(crate) busy: bool,
    pub(crate) report: Option<ImportResult>,
    pub(crate) export_warning: Option<String>,
    pub(crate) error: Option<String>,
    /// The module's chords, held while it is the shown one.
    chords: Vec<Registration>,
    _subscriptions: Vec<Subscription>,
}

impl CollectionsPanel {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = window.window_handle();
        let search = cx.new(|cx| InputState::new(window, cx));
        let tree = Key::new(COLLECTIONS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mode = win.stores.mode.clone();
        let mut subscriptions = vec![
            cx.observe_in(&mode, window, |this, _, window, cx| {
                this.hold_chords(window, cx);
            }),
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.debounce.call(cx, |this, cx| {
                        let value = this.search.read(cx).value().to_string();
                        this.set_query(&value, cx);
                    });
                }
            }),
        ];
        let watch = cx.new(|cx| TreeWatch {
            _subscription: tree.as_ref().map(|q| q.observe(cx)),
        });
        subscriptions.push(cx.observe(&watch, |this, _, cx| {
            this.stale = true;
            this.tree_changed(cx);
            cx.notify();
        }));
        let (weak, key) = (cx.weak_entity(), win.key.clone());
        subscriptions.push(hub::subscribe(MENU_IMPORT_POSTMAN, cx, move |push, cx| {
            if push.reaches(&key, handle, cx) {
                weak.update(cx, |this, cx| {
                    // The report and its errors show in this module's panel.
                    this.mode.update(cx, |mode, cx| mode.set_mode("api", cx));
                    this.import(cx);
                })
                .ok();
            }
        }));
        let expanded = Persisted::read::<Vec<String>>(EXPANDED_KEY, cx)
            .unwrap_or_default()
            .into_iter()
            .collect();
        let mut panel = Self {
            tabs: win.stores.tabs.clone(),
            mode,
            window: handle,
            search,
            show_search: false,
            debounce: Debounce::new(SEARCH_DEBOUNCE),
            query: String::new(),
            tree,
            expanded,
            selection: Selection::default(),
            renaming: None,
            rows: Rc::default(),
            list_rows: Vec::new(),
            stale: true,
            _watch: watch,
            list: ListHandle::new(),
            listed_focus: None,
            section_open: true,
            drag: None,
            busy: false,
            report: None,
            export_warning: None,
            error: None,
            problems: cx.new(|cx| ConfigProblems::new(win, window, cx)),
            chords: Vec::new(),
            _subscriptions: subscriptions,
        };
        panel.hold_chords(window, cx);
        panel.tree_changed(cx);
        panel
    }

    fn hold_chords(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode.read(cx).active() != "api" {
            self.chords.clear();
            return;
        }
        if !self.chords.is_empty() {
            return;
        }
        for (id, kind) in [
            (ShortcutId::AppNew, tabs::HTTP),
            (ShortcutId::AppNewAlternate, tabs::GRPC),
        ] {
            let tabs = self.tabs.clone();
            self.chords.push(Commands::register(
                window,
                id,
                move |_, cx| tabs::open(&tabs, kind, kira_wire::Json::Null, cx),
                cx,
            ));
        }
        let weak = cx.weak_entity();
        self.chords.push(Commands::register(
            window,
            ShortcutId::AppImport,
            move |_, cx| {
                weak.update(cx, |this, cx| this.import(cx)).ok();
            },
            cx,
        ));
        let handle = self.window;
        self.chords.push(Commands::register(
            window,
            ShortcutId::AppEnvironments,
            move |_, cx| {
                let open = kira_core::actions::OpenEnvironments {
                    collection_id: None,
                };
                kira_core::actions::Actions::run(open, handle, cx);
            },
            cx,
        ));
    }

    fn data<'a>(&'a self, cx: &'a App) -> Option<&'a CollectionsTree> {
        self.tree.as_ref()?.state(cx).data
    }

    pub(crate) fn items<'a>(&'a self, cx: &'a App) -> &'a [CollectionItem] {
        self.data(cx).map_or(&[], |t| t.items.as_slice())
    }

    fn collections<'a>(&'a self, cx: &'a App) -> &'a [CollectionSummary] {
        self.data(cx).map_or(&[], |t| t.collections.as_slice())
    }

    pub(crate) fn name_of(&self, picked: &Picked, cx: &App) -> String {
        if picked.kind == RowKind::Collection {
            self.collections(cx)
                .iter()
                .find(|c| c.id == picked.id)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        } else {
            self.items(cx)
                .iter()
                .find(|i| i.id == picked.id)
                .map(|i| i.name.clone())
                .unwrap_or_default()
        }
    }

    /// Bound tabs follow a rename.
    fn tree_changed(&mut self, cx: &mut Context<Self>) {
        let renames = tabs::sync_names(&self.tabs, self.items(cx), cx);
        tabs::rename(&self.tabs, renames, cx);
    }

    fn set_query(&mut self, value: &str, cx: &mut Context<Self>) {
        let query = value.trim().to_lowercase();
        if query != self.query {
            self.query = query;
            self.stale = true;
            cx.notify();
        }
    }

    pub(crate) fn expand(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.expanded.insert(key.to_owned()) {
            self.store_expanded(cx);
        }
    }

    fn collapse(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.expanded.remove(key) {
            self.store_expanded(cx);
        }
    }

    fn store_expanded(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        if let Err(error) = Persisted::write(EXPANDED_KEY, &self.expanded, cx) {
            kira_core::log::warn("api", "cannot keep the expanded rows", Some(&error));
        }
        cx.notify();
    }

    fn row(&self, key: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.key == key)
    }

    /// The twisty, and a double click on a collection or folder.
    pub(crate) fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(key) else { return };
        if !row.has_children {
            return;
        }
        if self.expanded.contains(key) {
            self.collapse(key, cx);
        } else {
            self.expand(key, cx);
        }
    }

    fn open(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(key).cloned() else {
            return;
        };
        if row.kind == RowKind::Request {
            self.open_request(&row, cx);
        } else {
            self.toggle(key, cx);
        }
    }

    pub(crate) fn begin_rename(&mut self, key: String, cx: &mut Context<Self>) {
        self.selection.only(&key);
        self.renaming = Some((key, None));
        cx.notify();
    }

    fn select(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) {
        let mods = window.modifiers();
        if mods.shift {
            let order: Vec<&str> = self.rows.iter().map(|r| r.key.as_str()).collect();
            self.selection.extend(key, &order, mods.secondary(cx));
        } else if mods.secondary(cx) {
            self.selection.toggle(key);
        } else {
            self.selection.only(key);
        }
        // A rename still waiting for its row is given up once another row is picked.
        if matches!(self.renaming, Some((_, None))) {
            self.renaming = None;
        }
        self.listed_focus = self.selection.focus().map(str::to_owned);
        // A toggle can leave the focus on a row other than the one pressed.
        if let Some(focus) = &self.listed_focus {
            self.list.set_active(SharedString::from(focus.clone()));
        }
        cx.notify();
    }

    /// A rename field is open. One still waiting for its row blocks nothing.
    fn editing(&self) -> bool {
        matches!(self.renaming, Some((_, Some(_))))
    }

    fn selected_rows(&self) -> Vec<Row> {
        self.rows
            .iter()
            .filter(|r| self.selection.contains(&r.key))
            .cloned()
            .collect()
    }

    /// Shows the matches of `query`, as typing it in the search box does.
    pub(crate) fn search_for(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_query(&query, cx);
        self.search
            .update(cx, |search, cx| search.set_value(query, window, cx));
    }

    pub(crate) fn ask_delete(&mut self, rows: &[Picked], cx: &mut Context<Self>) {
        let Some(dialog) = OverlayRegistry::of(self.window.window_id(), cx).map(|o| o.confirm)
        else {
            return;
        };
        menu::confirm_delete(self, &dialog, cx.weak_entity(), rows, cx);
    }

    fn menu_for(&self, key: &str, cx: &Context<Self>) -> Vec<MenuItem> {
        let Some(row) = self.row(key) else {
            return Vec::new();
        };
        let ctx = self.ctx(cx);
        if self.selection.contains(key) && self.selection.len() > 1 {
            let rows = self.selected_rows();
            let picked: Vec<Picked> = rows.iter().map(Row::picked).collect();
            let count = self.delete_plan(&picked, cx).0.len();
            menu::for_selection(&ctx, &rows, count, self.collections(cx), cx)
        } else {
            menu::for_row(&ctx, row, self.collections(cx), cx)
        }
    }

    fn ctx(&self, cx: &Context<Self>) -> Ctx {
        Ctx {
            panel: cx.weak_entity(),
            window: self.window,
        }
    }

    fn open_row_menu(
        &mut self,
        key: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !(self.selection.contains(key) && self.selection.len() > 1) {
            self.selection.only(key);
            self.listed_focus = Some(key.to_owned());
        }
        let items = self.menu_for(key, cx);
        open_menu(window, at, items, cx);
        cx.notify();
    }

    fn chord(&mut self, chord: &Shortcut, _: &mut Window, cx: &mut Context<Self>) {
        if self.editing() {
            cx.propagate();
            return;
        }
        if chord.id == ShortcutId::TreeSelectAll {
            let order: Vec<&str> = self.rows.iter().map(|r| r.key.as_str()).collect();
            self.selection.all(&order);
            cx.notify();
            return;
        }
        let Some(key) = self.selection.focus().map(str::to_owned) else {
            cx.propagate();
            return;
        };
        if chord.id == ShortcutId::TreeOpen {
            self.open(&key, cx);
            return;
        }
        let items = self.menu_for(&key, cx);
        let id = chord.id;
        let bound = items
            .iter()
            .any(|item| matches!(item, MenuItem::Item { shortcut, .. } if *shortcut == Some(id)));
        if !bound {
            cx.propagate();
            return;
        }
        // A menu row updates this panel, which is leased until the action returns.
        cx.defer(move |cx| {
            run_shortcut(&items, id, cx);
        });
    }

    /// Shift+arrows extend; Escape drops a drag, else the extra rows.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        match stroke.key.as_str() {
            "escape" if self.drag.take().is_some() => {
                cx.stop_active_drag(window);
            }
            "escape" if !self.editing() && self.selection.len() > 1 => {
                self.selection.collapse_to_focus();
            }
            "up" | "down" if stroke.modifiers.shift && !self.editing() => {
                let at = self
                    .selection
                    .focus()
                    .and_then(|f| self.rows.iter().position(|r| r.key == f));
                let Some(at) = at else { return };
                let to = if stroke.key == "up" {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(self.rows.len() - 1)
                };
                let key = self.rows[to].key.clone();
                let order: Vec<&str> = self.rows.iter().map(|r| r.key.as_str()).collect();
                self.selection.extend(&key, &order, false);
                self.list.set_active(SharedString::from(key.clone()));
                self.listed_focus = Some(key);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Takes the pressed row into the selection and returns how many rows the drag carries; a
    /// refused drag carries none.
    pub(crate) fn begin_drag(&mut self, key: &str, cx: &mut Context<Self>) -> usize {
        self.drag = None;
        if self.editing() {
            return 0;
        }
        if !self.selection.contains(key) {
            self.selection.only(key);
            self.listed_focus = Some(key.to_owned());
        }
        cx.notify();
        let picked: Vec<Picked> = self.selected_rows().iter().map(Row::picked).collect();
        let collections = picked
            .iter()
            .filter(|r| r.kind == RowKind::Collection)
            .count();
        let rows = if collections > 0 {
            // Collections drag among themselves only, and never over a filtered tree.
            if collections != picked.len() || !self.query.is_empty() {
                return 0;
            }
            Dragging::Collections(picked.into_iter().map(|r| r.id).collect())
        } else {
            let top = topmost(&picked, self.items(cx));
            Dragging::Items(top.into_iter().map(|r| r.id).collect())
        };
        let count = match &rows {
            Dragging::Items(ids) | Dragging::Collections(ids) => ids.len(),
        };
        if count > 0 {
            self.drag = Some(Drag {
                rows,
                hover: None,
                drop: None,
            });
        }
        count
    }

    /// `fraction` is the pointer's height within the row of `key`; `None` when it left the row.
    pub(crate) fn drag_over(&mut self, key: &str, fraction: Option<f32>, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        let Some(fraction) = fraction else {
            if let Some(drag) = &mut self.drag
                && drag.hover.as_deref() == Some(key)
            {
                drag.hover = None;
                if drag.drop.take().is_some() {
                    cx.notify();
                }
            }
            return;
        };
        let drop = self.drop_at(key, fraction, cx);
        if let Some(drag) = &mut self.drag {
            drag.hover = Some(key.to_owned());
            let same = match (&drag.drop, &drop) {
                (Some(a), Some(b)) => a.key == b.key && a.zone == b.zone,
                (None, None) => true,
                _ => false,
            };
            drag.drop = drop;
            if !same {
                cx.notify();
            }
        }
    }

    fn drop_at(&self, key: &str, fraction: f32, cx: &App) -> Option<Drop> {
        let drag = self.drag.as_ref()?;
        let row = self.row(key)?;
        match &drag.rows {
            // The top half of a header drops before its collection; anything else in its block
            // drops after, drawn at the block's last visible row.
            Dragging::Collections(moved) => {
                let edge = if row.kind == RowKind::Collection && fraction < 0.5 {
                    Edge::Before
                } else {
                    Edge::After
                };
                let order: Vec<String> =
                    self.collections(cx).iter().map(|c| c.id.clone()).collect();
                let order = collection_order_for(&order, moved, &row.collection_id, edge)?;
                let (key, zone) = if edge == Edge::Before {
                    (row.key.clone(), Zone::Before)
                } else {
                    let last = self
                        .rows
                        .iter()
                        .rev()
                        .find(|r| r.collection_id == row.collection_id)?;
                    (last.key.clone(), Zone::After)
                };
                Some(Drop {
                    key,
                    zone,
                    action: DropAction::Reorder(order),
                })
            }
            Dragging::Items(moved) => {
                let zone = zone_for(
                    row.kind,
                    row.expanded && row.has_children,
                    fraction,
                    !self.query.is_empty(),
                )?;
                let target = if row.kind == RowKind::Collection {
                    Target::Collection(&row.id)
                } else {
                    Target::Item(&row.id)
                };
                let place = placement_for(target, zone, moved, self.items(cx))?;
                Some(Drop {
                    key: row.key.clone(),
                    zone,
                    action: DropAction::Move(place),
                })
            }
        }
    }

    pub(crate) fn drop_rows(&mut self, cx: &mut Context<Self>) {
        match self.drag.take().and_then(|d| d.drop).map(|d| d.action) {
            Some(DropAction::Move(place)) => self.move_items(place, cx),
            Some(DropAction::Reorder(ids)) => self.reorder_collections(ids, cx),
            None => {}
        }
        cx.notify();
    }

    /// Rows for this draw; a row that left the list leaves the selection too.
    fn refresh_rows(&mut self, cx: &App) {
        if std::mem::take(&mut self.stale) {
            self.rebuild_rows(cx);
        }
        let focus = self.selection.focus();
        if focus != self.listed_focus.as_deref()
            && let Some(key) = focus
            && self.rows.iter().any(|r| r.key == key)
        {
            self.list.set_active(SharedString::from(key.to_owned()));
            self.listed_focus = Some(key.to_owned());
        }
    }

    fn rebuild_rows(&mut self, cx: &App) {
        let next = rows(
            self.collections(cx),
            self.items(cx),
            &self.expanded,
            &self.query,
        );
        let now: BTreeSet<&str> = next.iter().map(|r| r.key.as_str()).collect();
        let gone: BTreeSet<String> = self
            .rows
            .iter()
            .filter(|r| !now.contains(r.key.as_str()))
            .map(|r| r.key.clone())
            .collect();
        self.selection.drop_gone(&gone);
        // An open field whose row left the list could never settle.
        if let Some((key, Some(_))) = &self.renaming
            && !now.contains(key.as_str())
        {
            self.renaming = None;
        }
        self.list_rows = next
            .iter()
            .map(|r| {
                let mut row = ListRow::new(r.key.clone(), "collection-row");
                row.label = Some(r.name.clone().into());
                row.depth = r.depth;
                row.has_children = r.has_children;
                row.expanded = r.expanded;
                row
            })
            .collect();
        self.rows = Rc::new(next);
    }

    fn rename_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, None)) = &self.renaming else {
            return;
        };
        let key = key.clone();
        let Some(row) = self.row(&key).cloned() else {
            return;
        };
        let panel = cx.weak_entity();
        let cancelled = panel.clone();
        let label = t(cx, common::FIELD_NAME_LABEL, &[]);
        let editor = cx.new(|cx| {
            InlineEdit::new(
                "collection-rename-input",
                label,
                &row.name.clone(),
                move |name, _, cx: &mut App| {
                    let name = name.to_owned();
                    panel
                        .update(cx, |this, cx| {
                            this.renaming = None;
                            this.list.focus(SharedString::from(row.key.clone()));
                            this.rename(&row, name, cx);
                            cx.notify();
                        })
                        .ok();
                    Task::ready(Ok(()))
                },
                move |_, cx: &mut App| {
                    cancelled
                        .update(cx, |this, cx| {
                            if let Some((key, _)) = this.renaming.take() {
                                this.list.focus(SharedString::from(key));
                            }
                            cx.notify();
                        })
                        .ok();
                },
                window,
                cx,
            )
        });
        let focused = editor.clone();
        window.defer(cx, move |window, cx| {
            focused.update(cx, |editor, cx| editor.focus(window, cx));
        });
        self.renaming = Some((key, Some(editor)));
    }

    fn tree_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.rename_editor(window, cx);
        let height = match SettingsStore::get(cx).appearance.row_density.as_str() {
            "compact" => Density::Compact,
            _ => Density::Comfortable,
        }
        .row_height();
        let weak = cx.weak_entity();
        let selected = self.selection.clone();
        let drop = self
            .drag
            .as_ref()
            .and_then(|d| d.drop.as_ref())
            .map(|d| (d.key.clone(), d.zone));
        let dragging = self.drag.is_some();
        let renaming = self
            .renaming
            .as_ref()
            .and_then(|(key, editor)| Some((key.clone(), editor.clone()?)));
        let (rows, query, panel) = (self.rows.clone(), self.query.clone(), weak.clone());
        let list = virtual_list(
            "virtual-list",
            self.list_rows.clone(),
            height,
            move |at, _, cx| {
                let row = &rows[at.index];
                let view = RowView {
                    selected: selected.contains(&row.key),
                    dragged: dragging && selected.contains(&row.key),
                    drop: drop.as_ref().filter(|d| d.0 == row.key).map(|d| d.1),
                    query: &query,
                    rename: renaming.as_ref().filter(|r| r.0 == row.key).map(|r| &r.1),
                };
                row::render(row, &view, &panel, cx)
            },
        );
        let keyed = |f: fn(&mut Self, &str, &mut Window, &mut Context<Self>)| {
            let (weak, rows) = (weak.clone(), self.rows.clone());
            move |index: usize, window: &mut Window, cx: &mut App| {
                if let Some(row) = rows.get(index) {
                    weak.update(cx, |this, cx| f(this, &row.key, window, cx))
                        .ok();
                }
            }
        };
        let select = keyed(|this, key, window, cx| this.select(key, window, cx));
        let open = keyed(|this, key, _, cx| this.open(key, cx));
        let toggle = {
            let (weak, rows) = (weak.clone(), self.rows.clone());
            move |index: usize, expand: bool, _: &mut Window, cx: &mut App| {
                let Some(row) = rows.get(index) else { return };
                weak.update(cx, |this, cx| {
                    // By the flag: a search draws a row open that the stored set does not hold.
                    if expand {
                        this.expand(&row.key, cx);
                    } else {
                        this.collapse(&row.key, cx);
                    }
                })
                .ok();
            }
        };
        let menu = {
            let (weak, rows) = (weak.clone(), self.rows.clone());
            move |index: usize, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                if let Some(row) = rows.get(index) {
                    weak.update(cx, |this, cx| this.open_row_menu(&row.key, at, window, cx))
                        .ok();
                }
            }
        };
        list.handle(&self.list)
            .on_select(select)
            .on_open(open)
            .on_toggle(toggle)
            .on_menu(menu)
            .into_any_element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.tree.as_ref().map(|q| q.state(cx));
        let loaded = state.as_ref().is_some_and(|s| s.data.is_some());
        let load_error = state.and_then(|s| s.error).map(error_text);
        let empty = self.collections(cx).is_empty();
        let weak = cx.weak_entity();
        let strips = report::strips(self, &weak, self.window, load_error, cx);
        let column = div().flex().flex_col().size_full();
        if empty {
            let mut column = column.children(strips);
            if loaded {
                let state = empty_state(t(cx, studio::API_COLLECTIONS_EMPTY, &[]))
                    .description(t(cx, studio::API_COLLECTIONS_EMPTY_HINT, &[]))
                    .icon("folder-library")
                    .fill(true);
                column = column.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(mark("collections-empty", div().size_full().child(state))),
                );
            }
            return column.child(self.problems.clone()).into_any_element();
        }
        let mut column = column;
        if self.show_search {
            column = column.child(mark(
                "collections-search-group",
                div().p(px(lengths::S_2)).child(search_field(
                    "tree-search",
                    &self.search,
                    t(cx, common::ACTION_SEARCH_LABEL, &[]),
                    t(cx, common::ACTION_CLOSE_LABEL, &[]),
                )),
            ));
        }
        column = column.children(strips);
        let toggle = cx.listener(|this, open: &bool, _, cx| {
            this.section_open = *open;
            cx.notify();
        });
        column = column.child(
            disclosure("collections-category-toggle")
                .label(t(cx, studio::API_COLLECTIONS_TITLE, &[]))
                .open(self.section_open)
                .on_toggle(move |open, window, cx| toggle(&open, window, cx)),
        );
        if self.section_open {
            let tree = self.tree(window, cx);
            column = column.child(div().flex_1().min_h_0().child(tree));
        }
        column.child(self.problems.clone()).into_any_element()
    }

    /// The list with its chords, keys and background menu.
    fn tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let list = self.tree_list(window, cx);
        div()
            .key_context(Scope::Tree.key_context().unwrap_or_default())
            .size_full()
            .on_action(cx.listener(Self::chord))
            .on_key_down(cx.listener(Self::key_down))
            .on_drag_move::<DraggedRows>(cx.listener(
                |this, event: &gpui::DragMoveEvent<DraggedRows>, _, cx| {
                    // Outside every row there is nowhere to drop.
                    if !event.bounds.contains(&event.event.position)
                        && let Some(drag) = &mut this.drag
                        && drag.drop.take().is_some()
                    {
                        cx.notify();
                    }
                },
            ))
            .child(mark(
                "tree-background",
                div()
                    .size_full()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                            this.background_menu(event.position, window, cx);
                        }),
                    )
                    .child(list),
            ))
            .into_any_element()
    }

    fn background_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let items = menu::background(&self.ctx(cx), cx);
        open_menu(window, at, items, cx);
    }

    fn header_button(
        &self,
        id: &'static str,
        icon: &'static str,
        label: String,
        shortcut: Option<ShortcutId>,
        cx: &App,
    ) -> kira_ui::controls::ActionButton {
        let mut card = tooltip_card(label.clone());
        if let Some(shortcut) = shortcut {
            card = card.shortcut(chord(shortcut, cx));
        }
        action_button(id)
            .icon(icon)
            .label(label)
            .tooltip(card)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::KiraIcon)
    }
}

impl PanelSearch for CollectionsPanel {
    fn search_input(&self) -> &Entity<InputState> {
        &self.search
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        if self.collections(cx).is_empty() {
            return false;
        }
        self.show_search = true;
        true
    }

    fn typed(&mut self, value: &str, cx: &mut Context<Self>) {
        self.set_query(value, cx);
    }
}

impl Render for CollectionsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !cx.has_active_drag() {
            self.drag = None;
        }
        self.refresh_rows(cx);
        let toggle = cx.listener(|this, _: &(), window, cx| {
            this.show_search = !this.show_search && !this.collections(cx).is_empty();
            if this.show_search {
                this.search
                    .read(cx)
                    .presentation()
                    .focus_handle()
                    .clone()
                    .focus(window, cx);
            } else {
                this.search.update(cx, |s, cx| s.set_value("", window, cx));
                this.set_query("", cx);
            }
            cx.notify();
        });
        let search_label = if self.show_search {
            t(cx, common::ACTION_HIDE_SEARCH_LABEL, &[])
        } else {
            t(cx, common::ACTION_SEARCH_LABEL, &[])
        };
        let tabs = self.tabs.clone();
        let new_request = self
            .header_button(
                "new-request",
                "add",
                t(cx, studio::API_COMMON_NEW_REQUEST_LABEL, &[]),
                Some(ShortcutId::AppNew),
                cx,
            )
            .on_press(move |_, cx| tabs::open(&tabs, tabs::HTTP, kira_wire::Json::Null, cx));
        let weak = cx.weak_entity();
        let new_collection = self
            .header_button(
                "new-collection",
                "new-folder",
                t(cx, common::NEW_COLLECTION_LABEL, &[]),
                None,
                cx,
            )
            .on_press(move |_, cx| {
                weak.update(cx, |this, cx| this.create_collection(cx)).ok();
            });
        let handle = self.window;
        let environments = self
            .header_button(
                "api-environments",
                "server-environment",
                t(cx, studio::API_COMMON_ENVIRONMENTS_LABEL, &[]),
                Some(ShortcutId::AppEnvironments),
                cx,
            )
            .on_press(move |_, cx| {
                let open = kira_core::actions::OpenEnvironments {
                    collection_id: None,
                };
                kira_core::actions::Actions::run(open, handle, cx);
            });
        let body = self.body(window, cx);
        panel_search(div().size_full(), cx).child(
            panel(
                "collections-panel",
                t(cx, studio::API_COLLECTIONS_TITLE, &[]),
            )
            .action(
                action_button("toggle-search")
                    .icon("search")
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::KiraIcon)
                    .pressed(self.show_search)
                    .label(search_label)
                    .on_press(move |window, cx| toggle(&(), window, cx)),
            )
            .action(new_request)
            .action(new_collection)
            .action(environments)
            .body(body),
        )
    }
}
