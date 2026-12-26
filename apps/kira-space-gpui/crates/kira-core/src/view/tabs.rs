//! The tab strip bound to a window's tab store: each tab's title, icon, rail, badge and flags come
//! from its kind, and the close, move and activate gestures go to the store, which asks the
//! discard question once for what it closes.

use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, Entity, IntoElement, Modifiers, Render, SharedString,
    Subscription, Window,
};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{TabItem, TabTint, TornOff, tab_strip};
use kira_wire::bridge::TabDrop;
use kira_wire::model::TabRecord;

use super::hue::{band, current, hue};
use super::new_tab;
use crate::dialogs::context_menu::{ContextMenu, Entry, MenuItem};
use crate::shortcuts::{ShortcutId, chord};
use crate::tabs::repo::WORKBENCH_TAB_SCOPE;
use crate::tabs::store::TabsStore;
use crate::tabs::window_move::MoveTo;
use crate::tabs::{Redraw, TabIcon};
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
            let selection = store.selection();
            let mut item = TabItem::new(tab.id.clone(), title)
                .active(active == Some(tab.id.as_str()))
                .preview(store.is_preview(&tab.id));
            item.kind = Some(tab.kind.clone().into());
            // `tab.close` closes the active tab, so only its icon prints the chord.
            let close = t(
                cx,
                common::TAB_CLOSE_TOOLTIP,
                &[("title", item.title.to_string().into())],
            );
            let card = tooltip_card(close);
            item.close_tip = Some(if item.active {
                card.shortcut(chord(ShortcutId::TabClose, cx))
            } else {
                card
            });
            let Some(kind) = kind else { return item };
            if !kind.pinned() && selection.is_multi(WORKBENCH_TAB_SCOPE, &tab.id) {
                item.selected = Some(t(cx, workbench::TAB_STRIP_SELECTED_STATUS, &[]).into());
            }
            item = item.dirty(kind.is_dirty_tab(tab, cx)).pinned(kind.pinned());
            // A pinned tab carries no connection colour.
            if let Some(colour) = kind.rail_colour(tab, cx).filter(|_| !kind.pinned()) {
                item = item.rail(hue(&colour)).tint(tint(colour));
            }
            item = match kind.icon(tab, cx) {
                TabIcon::Named(name) => item.icon(name),
                TabIcon::File(path) => item.file_icon(path),
            };
            if kind.incognito(&tab.id, cx) {
                let tooltip = t(cx, studio::TAB_INCOGNITO_TOOLTIP, &[]);
                item = item.indicator("eye-closed", tooltip);
            }
            match kind.badge(tab, cx) {
                Some(badge) => item.badge(badge.icon, badge.tooltip),
                None => item,
            }
        })
        .collect()
}

fn tint(colour: SharedString) -> Option<TabTint> {
    let (rest, hover) = band(&colour)?;
    let hue = current(&colour).to_owned().into();
    Some(TabTint {
        colour,
        hue,
        rest,
        hover,
    })
}

fn entry(id: &str, label: SharedString) -> Entry {
    Entry {
        id: id.to_owned().into(),
        label,
        ..Entry::default()
    }
}

/// The strip's tabs a selection can hold, in order.
fn loose_ids(store: &TabsStore, key: &str) -> Vec<String> {
    store
        .tabs_for_workspace(key)
        .into_iter()
        .filter(|t| !store.kind(&t.kind).is_some_and(|k| k.pinned()))
        .map(|t| t.id.clone())
        .collect()
}

/// The selected tabs in strip order when `id` is in a set of two or more, else just `id`.
fn group_of(store: &TabsStore, id: &str) -> Vec<String> {
    let selection = store.selection();
    let Some(tab) = store.tab(id) else {
        return Vec::new();
    };
    if !selection.is_multi(WORKBENCH_TAB_SCOPE, id) {
        return vec![id.to_owned()];
    }
    loose_ids(store, &store.key_of(tab))
        .into_iter()
        .filter(|id| selection.is_multi(WORKBENCH_TAB_SCOPE, id))
        .collect()
}

/// The moves of `ids` to another window: a new one, or one the backend lists.
fn move_items(store: &Entity<TabsStore>, ids: &[String], multi: bool, cx: &App) -> Vec<MenuItem> {
    let held = store.read(cx);
    let Some(mover) = held.mover() else {
        return Vec::new();
    };
    let ids: Vec<String> = ids
        .iter()
        .filter(|id| {
            held.tab(id)
                .is_some_and(|t| mover.read(cx).can_move(held, t, cx))
        })
        .cloned()
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let count = [("count", Arg::Count(i64::try_from(ids.len()).unwrap_or(0)))];
    let say = |message, args: &[(&str, Arg)]| SharedString::from(t(cx, message, args));
    let send = |id: SharedString, label: SharedString, to: MoveTo| {
        let (mover, ids) = (mover.clone(), ids.clone());
        MenuItem::item(
            Entry {
                id,
                label,
                ..Entry::default()
            },
            move |cx: &mut App| {
                mover.update(cx, |m, cx| m.move_tabs(ids.clone(), to.clone(), cx));
            },
        )
    };
    let prefix = if multi { "move-selected-to" } else { "move-to" };
    let new_label = if multi {
        say(
            workbench::TAB_STRIP_MOVE_SELECTED_TO_NEW_WINDOW_LABEL,
            &count,
        )
    } else {
        say(workbench::TAB_STRIP_MOVE_TO_NEW_WINDOW_LABEL, &[])
    };
    let mut items = vec![send(
        format!("{prefix}-new-window").into(),
        new_label,
        MoveTo::NewWindow,
    )];
    let targets = mover.read(cx).targets();
    if !targets.is_empty() {
        let label = if multi {
            say(workbench::TAB_STRIP_MOVE_SELECTED_TO_WINDOW_LABEL, &count)
        } else {
            say(workbench::TAB_STRIP_MOVE_TO_WINDOW_LABEL, &[])
        };
        items.push(MenuItem::Submenu {
            entry: Entry {
                id: format!("{prefix}-window").into(),
                label,
                ..Entry::default()
            },
            items: targets
                .iter()
                .map(|target| {
                    let number = [("number", Arg::Count(target.number))];
                    send(
                        format!("{prefix}-window-{}", target.number).into(),
                        say(workbench::TAB_STRIP_MOVE_TO_WINDOW_OPTION, &number),
                        MoveTo::Window(target.key.clone()),
                    )
                })
                .collect(),
        });
    }
    items
}

/// The menu of a selection of two or more: close them or move them.
fn selection_menu(store: &Entity<TabsStore>, ids: &[String], cx: &App) -> Vec<MenuItem> {
    let count = [("count", Arg::Count(i64::try_from(ids.len()).unwrap_or(0)))];
    let label = t(cx, workbench::TAB_STRIP_CLOSE_SELECTED_LABEL, &count);
    let (closed, held) = (store.clone(), ids.to_vec());
    let mut items = vec![MenuItem::item(
        entry("close-selected", label.into()),
        move |cx: &mut App| closed.update(cx, |s, cx| s.close_tabs(&held, cx).detach()),
    )];
    let moves = move_items(store, ids, true, cx);
    if !moves.is_empty() {
        items.push(MenuItem::Separator);
        items.extend(moves);
    }
    items
}

/// The right-click menu of one tab: the closes, a duplicate, its moves, a copy of the name, then
/// what its kind adds. A pinned tab, which can be neither closed nor copied, has the name only. A
/// tab of a selection has the selection's menu.
pub fn tab_menu(store: &Entity<TabsStore>, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
    let (id, key) = (tab.id.clone(), store.read(cx).key_of(tab));
    let group = group_of(store.read(cx), &id);
    if group.len() > 1 {
        return selection_menu(store, &group, cx);
    }
    let say = |message, cx: &App| SharedString::from(t(cx, message, &[]));
    let item = |name: &str,
                label: SharedString,
                run: fn(&mut TabsStore, &str, &str, &mut Context<TabsStore>)| {
        let (store, id, key) = (store.clone(), id.clone(), key.clone());
        MenuItem::item(entry(name, label), move |cx: &mut App| {
            store.update(cx, |s, cx| run(s, &id, &key, cx));
        })
    };
    let kind = store.read(cx).kind(&tab.kind).cloned();
    let name = kind
        .as_ref()
        .map_or_else(|| tab.kind.clone().into(), |k| k.title(tab, cx));
    let copy_name = MenuItem::item(
        entry("copy-name", say(common::ACTION_COPY_NAME_LABEL, cx)),
        move |cx: &mut App| cx.write_to_clipboard(ClipboardItem::new_string(name.to_string())),
    );
    if kind.as_ref().is_some_and(|kind| kind.pinned()) {
        return vec![copy_name];
    }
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
            "duplicate-tab",
            say(workbench::TAB_STRIP_DUPLICATE_LABEL, cx),
            |s, id, _, cx| {
                s.duplicate(id, cx);
            },
        ),
    ];
    if let Some(MenuItem::Item { entry, .. }) = items.last_mut() {
        entry.icon = Some("files".into());
    }
    if let Some(MenuItem::Item { shortcut, .. }) = items.first_mut() {
        *shortcut = Some(ShortcutId::TabClose);
    }
    items.extend(move_items(store, std::slice::from_ref(&tab.id), false, cx));
    items.push(copy_name);
    if let Some(kind) = kind {
        items.extend(kind.menu_extras(tab, cx));
    }
    items
}

/// Primary-modifier click toggles, Shift-click selects a range, a plain click clears and
/// activates; a pinned tab never joins a set.
fn select_or_activate(
    store: &mut TabsStore,
    key: &str,
    id: &str,
    held: Modifiers,
    cx: &mut Context<TabsStore>,
) {
    let pinned = store
        .tab(id)
        .is_some_and(|t| store.kind(&t.kind).is_some_and(|k| k.pinned()));
    let active = store.active_id(key).map(str::to_owned);
    if !pinned && held.secondary(cx) {
        store
            .selection_mut()
            .toggle(WORKBENCH_TAB_SCOPE, id, active.as_deref());
    } else if !pinned && held.shift {
        let ordered = loose_ids(store, key);
        store
            .selection_mut()
            .range(WORKBENCH_TAB_SCOPE, &ordered, id, active.as_deref());
    } else {
        let anchor = (!pinned).then_some(id);
        store.selection_mut().clear(WORKBENCH_TAB_SCOPE, anchor);
        store.activate(id, cx);
    }
    cx.notify();
}

/// The tabs a drag of `id` out of the window takes with it.
fn torn_ids(store: &TabsStore, id: &str, cx: &App) -> Vec<String> {
    let Some(mover) = store.mover().map(|m| m.read(cx)) else {
        return Vec::new();
    };
    if !mover.drag_out() || !store.tab(id).is_some_and(|t| mover.can_move(store, t, cx)) {
        return Vec::new();
    }
    group_of(store, id)
        .into_iter()
        .filter(|id| store.tab(id).is_some_and(|t| mover.can_move(store, t, cx)))
        .collect()
}

fn tear_hint(store: &TabsStore, id: &str, cx: &App) -> Option<SharedString> {
    let count = torn_ids(store, id, cx).len();
    let words = match count {
        0 => return None,
        1 => t(cx, workbench::TAB_STRIP_TEAR_OFF_HINT, &[]),
        _ => {
            let count = [("count", Arg::Count(i64::try_from(count).unwrap_or(0)))];
            t(cx, workbench::TAB_STRIP_TEAR_OFF_MANY_HINT, &count)
        }
    };
    Some(words.into())
}

fn tear_off(store: &Entity<TabsStore>, id: &str, torn: TornOff, window: &mut Window, cx: &mut App) {
    let held = store.read(cx);
    let ids = torn_ids(held, id, cx);
    let Some(mover) = held.mover().cloned() else {
        return;
    };
    // A tab outside the selection leaves alone and drops it, as on the web.
    if !held.selection().is_multi(WORKBENCH_TAB_SCOPE, id) {
        store.update(cx, |s, cx| {
            s.selection_mut().clear(WORKBENCH_TAB_SCOPE, None);
            cx.notify();
        });
    }
    let size = window.viewport_size();
    let drop = TabDrop {
        client_x: f64::from(f32::from(torn.at.x)),
        client_y: f64::from(f32::from(torn.at.y)),
        grab_x: f64::from(f32::from(torn.grab.x)),
        grab_y: f64::from(f32::from(torn.grab.y)),
        inner_width: f64::from(f32::from(size.width)),
        inner_height: f64::from(f32::from(size.height)),
    };
    mover.update(cx, |m, cx| m.move_tabs(ids, MoveTo::Drop(drop), cx));
}

pub struct TabStripView {
    store: Entity<TabsStore>,
    workspace: Entity<WorkspaceStore>,
    menu: Entity<ContextMenu>,
    /// The workspace the selection belongs to.
    shown: String,
    /// One colour name for every tab's rail, over each kind's own.
    rail: Option<&'static str>,
    /// Whether the strip ends in the new tab button.
    adds: bool,
    _subscriptions: Vec<Subscription>,
}

impl TabStripView {
    pub fn new(
        store: Entity<TabsStore>,
        workspace: Entity<WorkspaceStore>,
        menu: Entity<ContextMenu>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
        ];
        let weak = cx.weak_entity();
        let redraw: Redraw = Rc::new(move |cx| {
            weak.update(cx, |_, cx| cx.notify()).ok();
        });
        for kind in store.read(cx).kinds() {
            subscriptions.extend(kind.watch(redraw.clone(), cx));
        }
        Self {
            store,
            workspace,
            menu,
            shown: String::new(),
            rail: None,
            adds: true,
            _subscriptions: subscriptions,
        }
    }

    /// A strip of a window that opens its tabs from elsewhere: no new tab button.
    #[must_use]
    pub fn without_add(mut self) -> Self {
        self.adds = false;
        self
    }

    /// Every tab wears the rail of colour `name`.
    pub fn rail(&mut self, name: Option<&'static str>, cx: &mut Context<Self>) {
        if self.rail != name {
            self.rail = name;
            cx.notify();
        }
    }
}

impl Render for TabStripView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = self.workspace.read(cx).visible_workspace(cx);
        // The set belongs to one tab list: a workspace change clears it, a gone tab leaves it.
        let changed = self.shown != key;
        self.shown.clone_from(&key);
        self.store.update(cx, |s, _| {
            let loose = loose_ids(s, &key);
            if changed {
                s.selection_mut().clear(WORKBENCH_TAB_SCOPE, None);
            } else {
                s.selection_mut().prune(WORKBENCH_TAB_SCOPE, &loose);
            }
        });
        let mut items = tab_items(self.store.read(cx), &key, cx);
        if let Some(name) = self.rail {
            items = items
                .into_iter()
                .map(|item| item.rail(hue(name)).tint(tint(name.into())))
                .collect();
        }
        let (activate, close, moved) = (self.store.clone(), self.store.clone(), self.store.clone());
        let promote = self.store.clone();
        let (menus, menu) = (self.store.clone(), self.menu.clone());
        let (escape, hinted, torn) = (self.store.clone(), self.store.clone(), self.store.clone());
        let slot = key.clone();
        let add = self
            .adds
            .then(|| new_tab::button(&key, &self.store, &self.workspace, cx))
            .flatten();
        let strip = tab_strip(TEST_ID, items);
        let strip = match add {
            Some(add) => strip.actions(add),
            None => strip,
        };
        strip
            .on_activate(move |id, window, cx| {
                let held = window.modifiers();
                activate.update(cx, |s, cx| select_or_activate(s, &slot, id, held, cx));
            })
            .on_promote(move |id, _, cx| {
                promote.update(cx, |s, cx| s.promote(id, cx));
            })
            .on_escape(move |_, cx| {
                escape.update(cx, |s, cx| {
                    let any = !s.selection().selected(WORKBENCH_TAB_SCOPE).is_empty();
                    s.selection_mut().clear(WORKBENCH_TAB_SCOPE, None);
                    cx.notify();
                    any
                })
            })
            .on_tear_off(
                move |id, cx| tear_hint(hinted.read(cx), id, cx),
                move |id, at, window, cx| tear_off(&torn, id, at, window, cx),
            )
            .on_close(move |id, _, cx| {
                // A dirty tab asks first; a decline leaves it open.
                close.update(cx, |s, cx| s.close_tab(id, cx)).detach();
            })
            .on_move(move |from, to, _, cx| {
                moved.update(cx, |s, cx| {
                    let group = group_of(s, from);
                    if group.len() > 1 {
                        s.move_tabs(&group, to, cx);
                    } else {
                        s.move_tab(from, to, cx);
                    }
                });
            })
            .on_context_menu(move |id, at, _, cx| {
                let Some(tab) = menus.read(cx).tab(id).cloned() else {
                    return;
                };
                // A menu on a tab outside the set drops the set, as a browser does.
                menus.update(cx, |s, cx| {
                    let pinned = s.kind(&tab.kind).is_some_and(|k| k.pinned());
                    if !pinned && !s.selection().is_multi(WORKBENCH_TAB_SCOPE, &tab.id) {
                        s.selection_mut().clear(WORKBENCH_TAB_SCOPE, None);
                        cx.notify();
                    }
                });
                let items = tab_menu(&menus, &tab, cx);
                menu.update(cx, |menu, cx| menu.open_at(at, items, None, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};
    use kira_backend::fake::Fake;
    use serde_json::json;

    use super::*;
    use crate::tabs::OpenTab;
    use crate::tabs::kinds::SpaceKind;
    use crate::terminals::Status;
    use crate::testing::StubHooks;
    use crate::windows::{WindowIdentity, WindowRole};

    #[gpui::test]
    fn the_strip_shows_what_each_kind_says_of_its_tab(cx: &mut TestAppContext) {
        let fake = Fake::new();
        fake.answer_later();
        let store = cx.update(|cx| {
            crate::testing::install_tabs_env(&fake, cx);
            cx.new(|cx| {
                TabsStore::new(
                    WindowIdentity::new("w1", WindowRole::Main),
                    SpaceKind::all(Rc::new(StubHooks {
                        repo_name: Some("Kira"),
                        colour: Some("red"),
                        session: Some((Status::Exited, Some(2))),
                        all_dirty: true,
                        ..StubHooks::default()
                    })),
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
        store.update(cx, |s, cx| {
            s.open(
                OpenTab {
                    kind: "terminal".into(),
                    state: json!({"cwd": "/x", "launchKind": "script", "color": "none"}),
                    workspace_id: Some("r".into()),
                    ..OpenTab::default()
                },
                cx,
            )
        });
        let items = cx.update(|cx| tab_items(store.read(cx), "r", cx));
        assert_eq!(items.len(), 3);
        let (graph, file, script) = (&items[0], &items[1], &items[2]);
        assert!(file.rail.is_some(), "the repository's colour");
        assert!(script.rail.is_none(), "a terminal's own colour, here none");
        let badge = script.badge.as_ref().map(|(icon, _)| icon.as_ref());
        assert_eq!(badge, Some("error"), "exit code 2");
        assert!(
            graph.pinned && !graph.dirty,
            "the graph sorts first, pinned"
        );
        assert!(file.dirty && file.preview && !file.pinned);
        assert_eq!(file.title, "a.rs");
        let ids = |kind: &str, cx: &mut TestAppContext| {
            cx.update(|cx| {
                let tab = store.read(cx).tabs().iter().find(|t| t.kind == kind);
                tab_menu(&store, &tab.cloned().unwrap(), cx)
                    .into_iter()
                    .filter_map(|item| match item {
                        MenuItem::Item { entry, .. } => Some(entry.id.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(ids("repo-graph", cx), ["copy-name"]);
        assert!(ids("repo-file", cx).contains(&"duplicate-tab".to_owned()));
    }
}
